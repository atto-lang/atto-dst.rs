use atto_dst::{AttoHypervisor, DecisionSource, Error, Replay, Seeded, Session, TimerQueue, TRACE_VERSION};

fn run<S: DecisionSource>(session: &mut Session<S>) -> Result<Vec<(u64, u64, &'static str)>, Error> {
    let mut queue = TimerQueue::default();
    queue.schedule_at(5, "a")?;
    queue.schedule_at(5, "b")?;
    queue.schedule_at(9, "c")?;
    let mut delivered = Vec::new();
    while let Some((id, message)) = queue.pop_next(session)? {
        delivered.push((queue.now(), id, message));
    }
    Ok(delivered)
}

#[test]
fn seeded_runs_and_replay_agree_over_many_seeds() {
    let mut orders = std::collections::BTreeSet::new();
    for seed in 0..256 {
        let mut a = Session::new(Seeded::new(seed), 3);
        let expected = run(&mut a).unwrap();
        let trace = a.finish().unwrap();
        let mut b = Session::new(Seeded::new(seed), 3);
        assert_eq!(run(&mut b).unwrap(), expected);
        assert_eq!(b.finish().unwrap(), trace);
        let mut replay = Session::new(Replay::new(trace.clone()).unwrap(), 3);
        assert_eq!(run(&mut replay).unwrap(), expected);
        assert_eq!(replay.finish().unwrap(), trace);
        assert_eq!(expected.iter().map(|x| x.0).collect::<Vec<_>>(), vec![5, 5, 9]);
        let mut ids = expected.iter().map(|x| x.1).collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(ids, vec![0, 1, 2]);
        orders.insert(expected[0].1);
    }
    assert_eq!(orders.len(), 2);
}

#[test]
fn replay_detects_site_option_and_selection_changes() {
    let mut source = Session::new(Seeded::new(0), 1);
    source.choose("site", &[1, 2]).unwrap();
    let trace = source.finish().unwrap();
    let mut replay = Session::new(Replay::new(trace.clone()).unwrap(), 2);
    assert_eq!(replay.choose("other", &[1, 2]), Err(Error::ReplayDiverged { index: 0 }));
    assert_eq!(replay.choose("site", &[1, 3]), Err(Error::ReplayDiverged { index: 0 }));
    assert_eq!(replay.choose("site", &[1, 2]), Err(Error::ReplayDiverged { index: 0 }));
    assert_eq!(replay.finish(), Err(Error::ReplayDiverged { index: 0 }));
    let mut invalid = trace.clone();
    invalid.decisions[0].selected = 99;
    let mut replay = Session::new(Replay::new(invalid).unwrap(), 1);
    assert_eq!(replay.choose("site", &[1, 2]), Err(Error::ReplayDiverged { index: 0 }));
    let mut replay = Session::new(Replay::new(trace.clone()).unwrap(), 2);
    replay.choose("site", &[1, 2]).unwrap();
    assert_eq!(replay.choose("extra", &[1]), Err(Error::ReplayExhausted));
    assert_eq!(replay.finish(), Err(Error::ReplayExhausted));
    let mut version = trace;
    version.version = TRACE_VERSION + 1;
    assert!(matches!(Replay::new(version), Err(Error::UnsupportedTraceVersion)));
}

#[test]
fn queue_does_not_advance_or_drop_on_budget_failure() {
    let mut queue = TimerQueue::default();
    queue.schedule_at(7, 42).unwrap();
    let mut exhausted = Session::new(Seeded::new(0), 0);
    assert_eq!(queue.pop_next(&mut exhausted), Err(Error::DecisionLimit));
    assert_eq!(queue.now(), 0);
    let mut available = Session::new(Seeded::new(0), 1);
    assert_eq!(queue.pop_next(&mut available), Ok(Some((0, 42))));
    assert_eq!(queue.now(), 7);
    assert_eq!(queue.schedule_at(6, 0), Err(Error::TimeReversal));
    assert_eq!(queue.schedule_after(u64::MAX, 0), Err(Error::Overflow));
    assert_eq!(queue.pop_next(&mut available), Ok(None));
}

#[test]
fn invalid_choices_are_rejected_without_recording() {
    struct Bad;
    impl DecisionSource for Bad {
        fn choose(&mut self, _: &str, _: &[u64]) -> Result<u64, Error> {
            Ok(99)
        }
    }
    let mut session = Session::new(Bad, 1);
    assert_eq!(session.choose("x", &[]), Err(Error::EmptyOptions));
    assert_eq!(session.choose("x", &[2, 1]), Err(Error::NonCanonicalOptions));
    assert_eq!(session.choose("x", &[1, 1]), Err(Error::NonCanonicalOptions));
    assert_eq!(session.choose("x", &[1, 2]), Err(Error::InvalidChoice));
    assert!(session.trace().decisions.is_empty());
    assert_eq!(AttoHypervisor::start(), Err(Error::BackendUnavailable));
}

#[cfg(feature = "antithesis")]
#[test]
fn sdk_choice_is_recordable_and_replayable() {
    use atto_dst::antithesis::{initialize, Antithesis};
    initialize();
    let mut session = Session::new(Antithesis, 1);
    let chosen = session.choose("sdk", &[11, 22, 33]).unwrap();
    assert!([11, 22, 33].contains(&chosen));
    let trace = session.finish().unwrap();
    let mut replay = Session::new(Replay::new(trace).unwrap(), 1);
    assert_eq!(replay.choose("sdk", &[11, 22, 33]).unwrap(), chosen);
    replay.finish().unwrap();
}

#[test]
fn unconsumed_replay_still_reports_trailing() {
    let mut source=Session::new(Seeded::new(0),1);
    source.choose("site",&[1]).unwrap();
    let replay=Session::new(Replay::new(source.finish().unwrap()).unwrap(),1);
    assert_eq!(replay.finish(),Err(Error::ReplayTrailing {remaining:1}));
}
