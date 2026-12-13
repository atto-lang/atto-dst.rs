use atto_dst::{Decision, DecisionSource, Error, Replay, Session, TimerQueue, Trace, TRACE_VERSION};
use atto_dst::wire::{decode, encode, WireError};

#[test]
fn canonical_golden_and_all_truncated_prefixes() {
    let trace = Trace { version: TRACE_VERSION, decisions: vec![Decision {
        site: "x".into(), options: vec![2, 7], selected: 7,
    }] };
    let expected = [
        65,68,83,84, 1,0,0,0, 1,0,0,0,
        1,0,0,0, 120, 2,0,0,0,
        2,0,0,0,0,0,0,0, 7,0,0,0,0,0,0,0, 7,0,0,0,0,0,0,0,
    ];
    assert_eq!(encode(&trace).unwrap(), expected);
    assert_eq!(decode(&expected).unwrap(), trace);
    for i in 0..expected.len() { assert!(decode(&expected[..i]).is_err()); }
    let mut extra = expected.to_vec(); extra.push(0);
    assert_eq!(decode(&extra), Err(WireError::Trailing));
    let mut bad = expected; bad[37] = 99;
    assert_eq!(decode(&bad), Err(WireError::InvalidDecision));
    let mut bad = expected; bad[16] = 255;
    assert_eq!(decode(&bad), Err(WireError::Utf8));
    let mut bad = expected; bad[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(decode(&bad), Err(WireError::Limit));
}

struct Script(Vec<u64>);
impl DecisionSource for Script {
    fn choose(&mut self, _: &str, options: &[u64]) -> Result<u64, Error> {
        if self.0.is_empty() { return Err(Error::ReplayExhausted); }
        let id = self.0.remove(0);
        if options.contains(&id) { Ok(id) } else { Err(Error::InvalidChoice) }
    }
    fn finish(&self) -> Result<(), Error> {
        if self.0.is_empty() { Ok(()) } else { Err(Error::ReplayTrailing { remaining: self.0.len() }) }
    }
}
fn execute<S: DecisionSource>(s: &mut Session<S>, times: [u64; 4]) -> Result<Vec<(u64,u64)>, Error> {
    let mut q = TimerQueue::default();
    for t in times { q.schedule_at(t, ())?; }
    let mut out = Vec::new();
    while let Some((id, ())) = q.pop_next(s)? { out.push((q.now(), id)); }
    Ok(out)
}

#[test]
fn exhaustive_four_events_three_timestamps() {
    let mut cases = 0;
    for a in 0..3 { for b in 0..3 { for c in 0..3 { for d in 0..3 {
        let times = [a,b,c,d];
        for i in 0..4 { for j in 0..4 { for k in 0..4 { for l in 0..4 {
            let order = [i,j,k,l];
            let mut distinct = order; distinct.sort_unstable();
            if distinct != [0,1,2,3] { continue; }
            let valid = order.windows(2).all(|w| times[w[0] as usize] <= times[w[1] as usize]);
            let mut s = Session::new(Script(order.to_vec()), 4);
            let actual = execute(&mut s, times);
            if valid {
                let expected: Vec<_> = order.iter().map(|&id| (times[id as usize], id)).collect();
                assert_eq!(actual.unwrap(), expected);
                let trace = s.finish().unwrap();
                let mut replay = Session::new(Replay::new(decode(&encode(&trace).unwrap()).unwrap()).unwrap(), 4);
                assert_eq!(execute(&mut replay, times).unwrap(), expected);
                replay.finish().unwrap();
            } else {
                assert_eq!(actual, Err(Error::InvalidChoice));
            }
            cases += 1;
        }}}}
    }}}}
    assert_eq!(cases, 1944);
}
