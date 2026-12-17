//! cargo test --test arena_transfer
//! Private actor arena after a quiescent turn. All edges are little-endian
//! byte offsets from the arena base. A receiver owns its copy. The source
//! address is sent separately only to prove relocation in this test.
use std::io::{Read, Write};
use std::process::{Command, Stdio};

const HEADER: usize = 24;
const NODE: usize = 12;
const SIZE: usize = HEADER + 2 * NODE;
fn word(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}
fn put(b: &mut [u8], at: usize, value: u32) {
    b[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

// Version, actor, epoch, inbox cursor, total, root. Each node contains
// a value and two references. A -> (B,B) preserves sharing, B -> (A,B) cycles.
fn fixture() -> Vec<u8> {
    [1u32, 42, 7, 1, 7, 24, 7, 36, 36, 11, 24, 36]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect()
}

fn validate(b: &[u8]) -> Result<(), &'static str> {
    if b.len() != SIZE || word(b, 0) != 1 || word(b, 4) != 42 || word(b, 8) != 7 {
        return Err("wrong schema, actor or epoch");
    }
    for at in [20, 28, 32, 40, 44] {
        let offset = word(b, at) as usize;
        if !(HEADER..SIZE).contains(&offset) || (offset - HEADER) % NODE != 0 {
            return Err("invalid reference");
        }
    }
    let cursor = word(b, 12) as usize;
    let inbox = [7u32, 11];
    if cursor > inbox.len() || word(b, 16) != inbox[..cursor].iter().sum::<u32>() {
        return Err("inconsistent cursor");
    }
    Ok(())
}

#[test]
fn destination() {
    if std::env::var_os("ATTO_TEST_RELOCATE").is_none() {
        return;
    }
    let mut input = std::io::stdin().lock();
    let mut addr = [0; 8];
    input.read_exact(&mut addr).unwrap();
    let old = u64::from_le_bytes(addr);
    let mut storage = vec![0u8; SIZE + 1];
    let start = usize::from(storage.as_ptr() as u64 == old);
    let b = &mut storage[start..start + SIZE];
    input.read_exact(b).unwrap();
    assert_ne!(old, b.as_ptr() as u64);
    validate(b).unwrap();
    let a = word(b, 20) as usize;
    let left = word(b, a + 4) as usize;
    let right = word(b, a + 8) as usize;
    assert_eq!(word(b, left + 4) as usize, a);
    assert_eq!(word(b, left + 8) as usize, left);
    assert_eq!(word(b, left), 11);
    put(b, left, 19);
    assert_eq!(word(b, right), 19);
    // Two deliveries of the same accepted record must advance once.
    for id in [2, 2] {
        if id == word(b, 12) + 1 {
            let total = word(b, 16) + 11;
            put(b, 16, total);
            put(b, 12, id);
        }
    }
    validate(b).unwrap();
    assert_eq!(word(b, 16), 18);
}

#[test]
fn two_isolated_receivers() {
    let image = fixture();
    let mut children = Vec::new();
    for _ in 0..2 {
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "destination"])
            .env("ATTO_TEST_RELOCATE", "1")
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        let mut pipe = child.stdin.take().unwrap();
        pipe.write_all(&(image.as_ptr() as u64).to_le_bytes())
            .unwrap();
        pipe.write_all(&image).unwrap();
        children.push(child);
    }
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    assert_eq!(image, fixture());
}

#[test]
fn malformed_images() {
    let image = fixture();
    for n in 0..SIZE {
        assert!(validate(&image[..n]).is_err());
    }
    for field in [0, 4, 8, 12, 16, 20, 28, 32, 40, 44] {
        for value in [0, 1, 23, 25, 48, u32::MAX] {
            if word(&image, field) == value {
                continue;
            }
            let mut copy = image.clone();
            put(&mut copy, field, value);
            assert!(validate(&copy).is_err(), "{field} {value}");
        }
    }
}

// A mutex models one linearizable authority. The full image comparison
// also catches local progress made since the copy was captured.
struct Authority {
    owner: u32,
    image: Vec<u8>,
}
impl Authority {
    fn activate(&mut self, candidate: u32, snapshot: &[u8]) -> bool {
        if self.owner != 1 || snapshot != self.image || validate(snapshot).is_err() {
            return false;
        }
        let Some(next) = word(snapshot, 8).checked_add(1) else {
            return false;
        };
        put(&mut self.image, 8, next);
        self.owner = candidate;
        true
    }
    fn apply_second(&mut self, owner: u32, epoch: u32) -> bool {
        if owner != self.owner || word(&self.image, 8) != epoch || word(&self.image, 12) != 1 {
            return false;
        }
        let total = word(&self.image, 16) + 11;
        put(&mut self.image, 16, total);
        put(&mut self.image, 12, 2);
        true
    }
}

#[test]
fn migration_fences_source_and_losing_copy() {
    use std::sync::{Barrier, Mutex};
    let state = Mutex::new(Authority {
        owner: 1,
        image: fixture(),
    });
    let start = Barrier::new(2);
    let contend = |id| {
        let copy = fixture();
        start.wait();
        state.lock().unwrap().activate(id, &copy)
    };
    std::thread::scope(|s| {
        let a = s.spawn(|| contend(2));
        let b = s.spawn(|| contend(3));
        assert_ne!(a.join().unwrap(), b.join().unwrap());
    });
    let mut live = state.into_inner().unwrap();
    let winner = live.owner;
    assert!(!live.apply_second(1, 7));
    assert!(!live.apply_second(5 - winner, 8));
    assert!(!live.apply_second(winner, 7));
    assert!(live.apply_second(winner, 8));
    assert!(!live.apply_second(winner, 8));
    assert_eq!(word(&live.image, 16), 18);
    let mut advanced = Authority {
        owner: 1,
        image: fixture(),
    };
    assert!(advanced.apply_second(1, 7));
    assert!(!advanced.activate(2, &fixture()));
}
