use atto_dst::{DecisionSource, Error, Replay, Session, TimerQueue};
use atto_dst::trace_codec::{decode, encode};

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
