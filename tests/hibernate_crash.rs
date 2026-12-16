//! cargo test --test hibernate_crash
//! Exercise process death on a local Unix filesystem. No power-loss guarantees.
//! The durable inbox is immutable. Only the published image authorizes skipping a row.
#![cfg(unix)]
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant},
};

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn pause_at(dir: &Path, cut: &str, stage: &str) {
    if stage == cut {
        fs::write(dir.join("ready"), stage).unwrap();
        // Exit even if the test driver disappears.
        thread::sleep(Duration::from_secs(30));
        panic!("driver did not stop the writer");
    }
}

#[test]
fn writer() {
    let Some(root) = env::var_os("ATTO_DST_CRASH_TEST_CHILD_DIR") else {
        return;
    };
    let dir = PathBuf::from(root);
    let cut = env::var("ATTO_DST_CRASH_TEST_STAGE").unwrap();
    let mut file = fs::File::create_new(dir.join("pending")).unwrap();
    file.write_all(b"1 ").unwrap();
    pause_at(&dir, &cut, "partial");
    file.write_all(b"7").unwrap();
    file.sync_all().unwrap();
    pause_at(&dir, &cut, "synced");
    fs::rename(dir.join("pending"), dir.join("current")).unwrap();
    pause_at(&dir, &cut, "published");
}

fn recover(image: &str, inbox: &str) -> (usize, u64) {
    let (cursor, total) = image.split_once(' ').unwrap();
    let mut cursor = cursor.parse::<usize>().unwrap();
    let mut total = total.parse::<u64>().unwrap();
    for (index, row) in inbox.lines().enumerate() {
        if index == cursor {
            total += row.parse::<u64>().unwrap();
            cursor += 1;
        }
    }
    (cursor, total)
}

#[test]
fn kill_then_restore() {
    for (cut, expected) in [("partial", "0 0"), ("synced", "0 0"), ("published", "1 7")] {
        let dir = env::temp_dir().join(format!("atto-hibernate-{}-{cut}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let _cleanup = Scratch(dir.clone());
        fs::write(dir.join("current"), "0 0").unwrap();
        fs::write(dir.join("inbox"), "7\n11\n").unwrap();
        let mut child = Command::new(env::current_exe().unwrap())
            .args(["--exact", "writer", "--nocapture"])
            .env("ATTO_DST_CRASH_TEST_CHILD_DIR", &dir)
            .env("ATTO_DST_CRASH_TEST_STAGE", cut)
            .spawn()
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        while !dir.join("ready").exists() && Instant::now() < deadline {
            assert!(
                child.try_wait().unwrap().is_none(),
                "writer exited before {cut}"
            );
            thread::sleep(Duration::from_millis(5));
        }
        child.kill().unwrap();
        let status = child.wait().unwrap();
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(9));
        assert!(dir.join("ready").exists(), "timeout at {cut}");
        let image = fs::read_to_string(dir.join("current")).unwrap();
        assert_eq!(image, expected, "{cut}");
        let inbox = fs::read_to_string(dir.join("inbox")).unwrap();
        assert_eq!(recover(&image, &inbox), (2, 18), "{cut}");
        assert_eq!(recover("0 7", &inbox), (2, 25), "split cursor control");
    }
}
