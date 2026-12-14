use atto_dst::explore::{explore, ExploreError, Summary, MAX_DEPTH, MAX_RUNS};
use atto_dst::{Error, Replay, Session, TimerQueue};

#[test]
fn exhausts_all_six_equal_time_delivery_orders() {
    let mut orders = std::collections::BTreeSet::new();
    let summary = explore(6, 3, |s| {
        let mut q = TimerQueue::default();
        for id in 0..3 { q.schedule_at(2, id)?; }
        let mut order = Vec::new();
        while let Some((_, payload)) = q.pop_next(s)? { order.push(payload); }
        Ok(order)
    }, |trace, order| {
        assert!(orders.insert(order.clone()));
        let mut q = TimerQueue::default();
        for id in 0..3 { q.schedule_at(2, id).unwrap(); }
        let mut replay = Session::new(Replay::new(trace.clone()).unwrap(), 3);
        let mut replayed = Vec::new();
        while let Some((_, payload)) = q.pop_next(&mut replay).unwrap() {
            replayed.push(payload);
        }
        assert_eq!(&replayed, order);
        replay.finish().unwrap();
    }).unwrap();
    assert_eq!(summary, Summary { runs: 6, complete: true });
    assert_eq!(orders.len(), 6);
}

#[test]
fn handles_variable_depth_and_exact_budget() {
    let mut outcomes = Vec::new();
    let s = explore(3, 2, |s| {
        let first = s.choose("first", &[1, 2])?;
        let second = if first == 1 { s.choose("second", &[10, 20])? } else { 0 };
        Ok((first, second))
    }, |_, outcome| outcomes.push(*outcome)).unwrap();
    assert_eq!(outcomes, vec![(1, 10), (1, 20), (2, 0)]);
    assert_eq!(s, Summary { runs: 3, complete: true });
}

#[test]
fn budget_is_not_reported_as_exhaustion() {
    let s = explore(2, 1, |s| s.choose("root", &[1, 2, 3]), |_, _| {}).unwrap();
    assert_eq!(s, Summary { runs: 2, complete: false });
    let s = explore(1, 0, |_| Ok(()), |_, _| {}).unwrap();
    assert_eq!(s, Summary { runs: 1, complete: true });
    assert_eq!(explore(0, 1, |_| Ok(()), |_, _| {}), Err(ExploreError::InvalidBudget));
    assert_eq!(explore(MAX_RUNS + 1, 1, |_| Ok(()), |_, _| {}), Err(ExploreError::InvalidBudget));
    assert_eq!(explore(1, MAX_DEPTH + 1, |_| Ok(()), |_, _| {}), Err(ExploreError::InvalidBudget));
}

#[test]
fn changed_prefix_is_rejected_and_partial_trace_retained() {
    let mut runs = 0;
    let result = explore(3, 2, |s| {
        runs += 1;
        s.choose("root", &[1])?;
        s.choose("branch", if runs == 1 { &[2, 3] } else { &[2, 4] })
    }, |_, _| {});
    match result {
        Err(ExploreError::Model { error: Error::ReplayDiverged { index: 1 }, partial }) => {
            assert_eq!(partial.decisions.len(), 1);
            assert_eq!(partial.decisions[0].site, "root");
        }
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn missing_prefix_and_excess_depth_are_not_success() {
    let mut runs = 0;
    let result = explore(2, 1, |s| {
        runs += 1;
        if runs == 1 { s.choose("root", &[1, 2])?; }
        Ok(())
    }, |_, _| {});
    assert_eq!(result, Err(ExploreError::Prefix(Error::ReplayTrailing { remaining: 1 })));
    let result = explore(1, 1, |s| {
        s.choose("one", &[1])?;
        s.choose("two", &[2])
    }, |_, _| {});
    match result {
        Err(ExploreError::Model { error: Error::DecisionLimit, partial }) =>
            assert_eq!(partial.decisions.len(), 1),
        other => panic!("unexpected outcome: {other:?}"),
    }
}

#[test]
fn swallowed_prefix_divergence_cannot_report_complete() {
    let mut runs=0;
    let result=explore(2,2,|s| {
        runs+=1;
        if runs==1 { s.choose("root",&[1,2])?; }
        else {
            assert_eq!(s.choose("changed",&[1,2]),Err(Error::ReplayDiverged { index:0 }));
            assert_eq!(s.choose("root",&[1,2]),Err(Error::ReplayDiverged { index:0 }));
        }
        Ok(())
    },|_,_|{});
    assert_eq!(result,Err(ExploreError::Prefix(Error::ReplayDiverged {index:0})));
}
