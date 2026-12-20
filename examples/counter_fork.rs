//! Replay a common prefix to a checked barrier. No native heap capture.
use atto_dst::{Actors, DecisionSource, Replay, Session, Trace};
use atto_dst::actors::{Event, Rejection};
use atto_dst::lifecycle::{Fault, StopKind};

struct First;
impl DecisionSource for First {
    fn choose(&mut self, _: &str, options: &[u64]) -> Result<u64, atto_dst::Error> {
        Ok(options[0])
    }
}

fn run(source: impl DecisionSource, branch: &str) -> (Trace, Vec<String>) {
    let mut s = Session::new(source, 12);
    let mut actors = Actors::new(2, 3, 6).unwrap();
    let a = actors.register(1, 9).unwrap();
    let b = actors.register(2, 9).unwrap();
    let mut state = [(0u64, 0u64); 2]; // durable (cursor, total) pairs
    let mut log = Vec::new();
    let mut drain = |actors: &mut Actors<(u64,u64)>, s: &mut Session<_>, log: &mut Vec<String>| {
        while let Some(event) = actors.next(s).unwrap() {
            let Event::Data {recipient, envelope} = event else { panic!("unexpected CONTROL") };
            let (id, delta) = envelope.payload;
            let (cursor, total) = &mut state[recipient.slot as usize - 1];
            if id > *cursor {
                assert_eq!(id, *cursor + 1);
                *total += delta;
                *cursor = id;
            }
            log.push(format!("data {} {} {} {} {}", recipient.slot, recipient.generation, id, cursor, total));
        }
        state
    };
    actors.send(a, (1, 7)).unwrap();
    actors.send(b, (1, 11)).unwrap();
    let before = drain(&mut actors, &mut s, &mut log);
    actors.send(a, (2, 3)).unwrap();
    actors.send(b, (2, 5)).unwrap();
    assert_eq!(before, [(1, 7), (1, 11)]);
    assert_eq!((actors.pending_data(), actors.pending_control()), (2, 0));
    log.push("ready 1 7 1 11 2 0".into());
    match branch {
        "normal" => (),
        "duplicate" => { actors.send(a, (2, 3)).unwrap(); }
        "crash" | "retry" => {
            let retired = actors.stop(a, StopKind::Panicked).unwrap();
            assert_eq!(retired.len(), 1);
            assert_eq!(retired[0].payload, (2, 3));
            let Some(Event::Control(n)) = actors.next(&mut s).unwrap() else { panic!("missing CONTROL") };
            assert_eq!((n.child, n.supervisor, n.kind), (a, 9, StopKind::Panicked));
            let fresh = actors.restart(a).unwrap();
            assert_eq!(fresh.generation, 1);
            assert_eq!(actors.send(a, (2, 3)).unwrap_err().reason, Rejection::Lifecycle(Fault::Stale));
            log.push("restart 1 1".into());
            if branch == "retry" { actors.send(fresh, retired[0].payload).unwrap(); }
        }
        _ => panic!("unknown branch"),
    }
    let after = drain(&mut actors, &mut s, &mut log);
    assert_eq!(after, [if branch == "crash" { (1,7) } else { (2,10) }, (2,16)]);
    assert_eq!((actors.pending_data(), actors.pending_control()), (0,0));
    (s.finish().unwrap(), log)
}

fn main() {
    let mut prefix = None;
    for branch in ["normal", "duplicate", "crash", "retry"] {
        let (trace, log) = run(First, branch);
        let barrier = (trace.decisions[..2].to_vec(), log[..3].to_vec());
        assert_eq!(&*prefix.get_or_insert_with(|| barrier.clone()), &barrier);
        let replay = run(Replay::new(trace.clone()).unwrap(), branch);
        assert_eq!(replay.0, trace);
        assert_eq!(replay.1, log);
        println!("branch {branch}");
        for line in log { println!("{line}"); }
    }
}
