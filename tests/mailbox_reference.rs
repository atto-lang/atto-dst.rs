use atto_dst::{DecisionSource, Error, Session};
use atto_dst::mailbox::{Admission, Mailboxes};

struct Fixed(u64);
impl DecisionSource for Fixed {
    fn choose(&mut self, _: &str, _: &[u64]) -> Result<u64, Error> { Ok(self.0) }
}

fn check(mut code: usize, depth: usize) {
    let mut m = Mailboxes::new(2, 2, 3).unwrap();
    m.register(0).unwrap();
    m.register(1).unwrap();
    // Independent reference: one ordered list of accepted but undelivered
    // (message ID, actor, payload) triples, not separate per-actor queues.
    let mut ref_pending: Vec<(u64,u64,u64)> = Vec::new();
    let mut closed = [false;2];
    let mut next = 0;
    for i in 0..depth {
        let op = code % 6;
        code /= 6;
        let actor = (op % 2) as u64;
        let a = actor as usize;
        match op / 2 {
            0 => {
                let payload = i as u64;
                let expected = if closed[a] { Some(Admission::Closed) }
                    else if ref_pending.len() == 3
                        || ref_pending.iter().filter(|x| x.1==actor).count()==2 {
                        Some(Admission::Full)
                    } else { None };
                match expected {
                    Some(reason) => {
                        let rejected = m.send(actor,payload).unwrap_err();
                        assert_eq!((rejected.reason,rejected.payload),(reason,payload));
                    }
                    None => {
                        assert_eq!(m.send(actor,payload).unwrap(),next);
                        ref_pending.push((next,actor,payload));
                        next += 1;
                    }
                }
            }
            1 => { m.close(actor).unwrap(); closed[a]=true; }
            2 => {
                let pos=ref_pending.iter().position(|x| x.1==actor);
                let selected=pos.map(|p|ref_pending[p].0).unwrap_or(u64::MAX);
                let mut session=Session::new(Fixed(selected),1);
                let delivered=m.deliver(&mut session);
                if let Some(p)=pos {
                    let expected=ref_pending.remove(p);
                    let actual=delivered.unwrap().unwrap();
                    assert_eq!((actual.id,actual.actor,actual.payload),expected);
                    assert_eq!(session.finish().unwrap().decisions.len(),1);
                } else if ref_pending.is_empty() {
                    assert_eq!(delivered.unwrap(),None);
                    assert!(session.finish().unwrap().decisions.is_empty());
                } else {
                    assert_eq!(delivered,Err(Error::InvalidChoice));
                    assert!(session.trace().decisions.is_empty());
                }
            }
            _ => unreachable!(),
        }
        assert_eq!(m.pending(),ref_pending.len());
    }
    // Drain remaining accepted messages in their original global order.
    for (id,actor,payload) in ref_pending {
        let mut session=Session::new(Fixed(id),1);
        let e=m.deliver(&mut session).unwrap().unwrap();
        assert_eq!((e.id,e.actor,e.payload),(id,actor,payload));
        session.finish().unwrap();
    }
    assert_eq!(m.pending(),0);
}

#[test]
fn exhaustive_six_operation_prefixes_match_reference() {
    for code in 0..6usize.pow(6) { check(code,6); }
}
