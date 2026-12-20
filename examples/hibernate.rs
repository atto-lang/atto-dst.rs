//! One durable counter, two accepted messages and a delayed write from its old owner.
//! cargo run --example hibernate [--features antithesis]
//! cargo test --example hibernate
//! Hosted runner: launch with --features antithesis inside the instrumented guest.
//! The model controls only explicit choices. The VM controls the surrounding system.
use atto_dst::{trace_codec, DecisionSource, Error, Replay, Session, Trace};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Image {
    count: u64,
    cursor: u64,
}

impl Image {
    fn deliver(&mut self, id: u64) {
        if id == self.cursor + 1 {
            self.count += 1;
            self.cursor = id;
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Policy {
    Atomic,
    SplitCursor,
    IgnoreFence,
}

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    image: Image,
    stale_accepted: bool,
}

impl Outcome {
    fn safe(&self) -> bool {
        !self.stale_accepted
            && self.image
                == (Image {
                    count: 2,
                    cursor: 2,
                })
    }
}

fn run(s: &mut Session<impl DecisionSource>, policy: Policy) -> Result<Outcome, Error> {
    let mut disk = Image::default();
    let mut pending = disk;
    pending.deliver(1);
    // The inbox survives independently. 0 = before write, 1 = staged, 2 = published.
    match s.choose("hibernate.publish", &[0, 1, 2])? {
        2 => disk = pending,
        1 if policy == Policy::SplitCursor => disk.count = pending.count,
        _ => {}
    }
    let old_epoch = 1;
    let active_epoch = old_epoch + 1;
    let delayed = s.choose("hibernate.old_write", &[0, 1, 2, 3])?;
    let duplicate = s.choose("hibernate.retry", &[1, 2])?;
    let mut stale_accepted = false;
    // Redeliver accepted records across the wake boundary, with one duplicate.
    for (slot, id) in [1, 2, duplicate].into_iter().enumerate() {
        disk.deliver(id);
        if delayed == slot as u64 + 1
            && (old_epoch == active_epoch || policy == Policy::IgnoreFence)
        {
            disk = pending;
            stale_accepted = true;
        }
    }
    Ok(Outcome {
        image: disk,
        stale_accepted,
    })
}

fn replay(trace: &Trace, policy: Policy) -> Outcome {
    let bytes = trace_codec::encode(trace).unwrap();
    let mut s = Session::new(
        Replay::new(trace_codec::decode(&bytes).unwrap()).unwrap(),
        3,
    );
    let outcome = run(&mut s, policy).unwrap();
    assert_eq!(s.finish().unwrap(), *trace);
    outcome
}

fn main() {
    #[cfg(feature = "antithesis")]
    let source = {
        use atto_dst::antithesis::*;
        initialize();
        setup_complete(&Default::default());
        Antithesis
    };
    #[cfg(not(feature = "antithesis"))]
    let source = atto_dst::Seeded::new(42);
    let mut s = Session::new(source, 3);
    let outcome = run(&mut s, Policy::Atomic).unwrap();
    let trace = s.finish().unwrap();
    println!("{trace:?} {outcome:?}");
    assert_eq!(replay(&trace, Policy::Atomic), outcome);
    assert!(outcome.safe(), "{trace:?}");
}

#[test]
fn explore_and_reproduce() {
    for (policy, expected) in [
        (Policy::Atomic, 0),
        (Policy::SplitCursor, 8),
        (Policy::IgnoreFence, 18),
    ] {
        let mut violations = 0;
        let summary = atto_dst::explore::explore(
            32,
            3,
            |s| run(s, policy),
            |trace, outcome| {
                assert_eq!(&replay(trace, policy), outcome);
                if !outcome.safe() {
                    violations += 1;
                }
            },
        )
        .unwrap();
        assert!(summary.complete);
        assert_eq!(summary.runs, 24);
        assert_eq!(violations, expected);
    }
}
