use atto_dst::{DecisionSource, Error, Replay, Seeded, Session};
use atto_dst::mailbox::{Admission, Mailboxes, Rejected};
use atto_dst::explore::{explore, Summary};
use atto_dst::trace_codec::{decode, encode};

fn fixture() -> Mailboxes<u64> {
    let mut m = Mailboxes::new(2, 2, 4).unwrap();
    m.register(40).unwrap();
    m.register(10).unwrap();
    for (a,p) in [(40,1),(10,2),(40,3),(10,4)] { m.send(a,p).unwrap(); }
    m.close(40).unwrap();
    m
}

fn drain<S: DecisionSource>(m: &mut Mailboxes<u64>, s: &mut Session<S>)
    -> Result<Vec<u64>, Error>
{
    let mut out = Vec::new();
    while let Some(e) = m.deliver(s)? { out.push(e.id); }
    assert_eq!(m.pending(),0);
    Ok(out)
}

#[test]
fn all_six_fifo_interleavings_and_wire_replay() {
    let mut orders = std::collections::BTreeSet::new();
    let summary = explore(6,4,|s| drain(&mut fixture(),s),|trace,order| {
        assert!(orders.insert(order.clone()));
        assert!(order.iter().position(|x| *x==0).unwrap()<order.iter().position(|x| *x==2).unwrap());
        assert!(order.iter().position(|x| *x==1).unwrap()<order.iter().position(|x| *x==3).unwrap());
        let decoded=decode(&encode(trace).unwrap()).unwrap();
        let mut replay=Session::new(Replay::new(decoded).unwrap(),4);
        assert_eq!(drain(&mut fixture(),&mut replay).unwrap(),*order);
        replay.finish().unwrap();
    }).unwrap();
    assert_eq!(summary,Summary { runs:6,complete:true });
}

#[test]
fn rejection_returns_payload_and_does_not_consume_ids() {
    let mut m=Mailboxes::new(2,1,2).unwrap();
    m.register(1).unwrap();
    m.register(2).unwrap();
    assert_eq!(m.register(1),Err(Admission::DuplicateActor));
    assert_eq!(m.register(3),Err(Admission::ActorLimit));
    assert_eq!(m.send(3,String::from("unknown")),Err(Rejected {reason:Admission::UnknownActor,payload:"unknown".into()}));
    assert_eq!(m.send(1,"a".into()),Ok(0));
    assert_eq!(m.send(1,"full".into()),Err(Rejected {reason:Admission::Full,payload:"full".into()}));
    m.close(1).unwrap();
    m.close(1).unwrap();
    assert_eq!(m.send(1,"closed".into()),Err(Rejected {reason:Admission::Closed,payload:"closed".into()}));
    assert_eq!(m.send(2,"b".into()),Ok(1));
    assert_eq!(m.pending(),2);
    let mut s=Session::new(Seeded::new(0),2);
    let mut ids=Vec::new();
    while let Some(e)=m.deliver(&mut s).unwrap() { ids.push(e.id); }
    ids.sort_unstable(); assert_eq!(ids,vec![0,1]);
    assert_eq!(m.send(2,"c".into()),Ok(2));
    s.finish().unwrap();
}

#[test]
fn total_budget_and_failed_choice_are_atomic() {
    let mut m=Mailboxes::new(2,2,2).unwrap();
    m.register(1).unwrap(); m.register(2).unwrap();
    m.send(1,10).unwrap(); m.send(2,20).unwrap();
    assert_eq!(m.send(2,30),Err(Rejected {reason:Admission::Full,payload:30}));
    let mut s=Session::new(Seeded::new(0),0);
    assert_eq!(m.deliver(&mut s),Err(Error::DecisionLimit));
    assert_eq!(m.pending(),2);
    let mut s=Session::new(Seeded::new(0),2);
    assert_eq!(drain(&mut m,&mut s).unwrap().len(),2);
    assert_eq!(s.finish().unwrap().decisions.len(),2);
}

#[test]
fn replay_rejects_different_ready_heads_without_consuming_message() {
    let mut m=fixture();
    let mut s=Session::new(Seeded::new(0),4);
    m.deliver(&mut s).unwrap();
    let trace=s.finish().unwrap();
    let mut m=Mailboxes::new(2,2,4).unwrap();
    m.register(40).unwrap(); m.send(40,1).unwrap();
    let mut s=Session::new(Replay::new(trace).unwrap(),4);
    assert_eq!(m.deliver(&mut s),Err(Error::ReplayDiverged { index:0 }));
    assert_eq!(m.pending(),1);
}

#[test]
fn empty_and_invalid_limits() {
    assert!(matches!(Mailboxes::<()>::new(0,1,1),Err(Admission::InvalidLimits)));
    assert!(matches!(Mailboxes::<()>::new(1,2,1),Err(Admission::InvalidLimits)));
    let mut m=Mailboxes::<()>::new(1,1,1).unwrap();
    let mut s=Session::new(Seeded::new(0),0);
    assert_eq!(m.close(1),Err(Admission::UnknownActor));
    assert_eq!(m.deliver(&mut s).unwrap(),None);
    assert!(s.finish().unwrap().decisions.is_empty());
}
