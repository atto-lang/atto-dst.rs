use atto_dst::{actors::{Event, Rejection}, checkpoint::ScalarWorld,
               lifecycle::{ActorKey, Fault, StopKind}, Error};

type World = ScalarWorld<4>;

fn deliver(w: &mut World) -> u64 {
    let Some(Event::Data { recipient, envelope }) = w.actors.next(&mut w.session).unwrap()
        else { panic!("expected DATA") };
    let i = 2 * (recipient.slot as usize - 1);
    let (seq, amount) = envelope.payload;
    assert_eq!(w.state[i] + 1, seq);
    w.state[i] = seq;
    w.state[i+1] += amount;
    envelope.id
}

fn ready(w: &World) -> bool {
    w.state == [1,7,1,11] && w.actors.pending_data() == 2
        && w.actors.pending_control() == 0 && w.timers.now() == 5
}

fn setup(seed: u64) -> (World, ActorKey, ActorKey) {
    let mut w = World::new(2, 3, 6, seed, 16).unwrap();
    let a = w.actors.register(1, 9).unwrap();
    let b = w.actors.register(2, 9).unwrap();
    assert!(w.checkpoint_if(ready).is_none());
    w.actors.send(a,(1,7)).unwrap();
    w.actors.send(b,(1,11)).unwrap();
    deliver(&mut w);
    deliver(&mut w);
    w.timers.schedule_at(5,(a,2,3)).unwrap();
    let (_, (key, seq, delta)) = w.timers.pop_next(&mut w.session).unwrap().unwrap();
    w.actors.send(key,(seq,delta)).unwrap();
    w.actors.send(b,(2,5)).unwrap();
    w.timers.schedule_after(8,(a,3,1)).unwrap();
    w.timers.schedule_after(8,(b,3,2)).unwrap();
    (w,a,b)
}

fn finish(w: &mut World) -> Vec<u64> {
    let mut ids = vec![deliver(w), deliver(w)];
    assert_eq!(w.state,[2,10,2,16]);
    while let Some((id,(key,seq,amount))) = w.timers.pop_next(&mut w.session).unwrap() {
        assert_eq!(w.timers.now(),13);
        ids.push(id);
        ids.push(w.actors.send(key,(seq,amount)).unwrap());
        deliver(w);
    }
    assert_eq!(w.state,[3,11,3,18]);
    ids
}

#[test]
fn restored_suffix_matches_uninterrupted_run() {
    for seed in 0..128 {
        let (mut original, a, _) = setup(seed);
        let image = original.checkpoint_if(ready).unwrap();
        let prefix = original.session.trace().clone();
        let ids = finish(&mut original);
        let expected = original.session.finish().unwrap();
        let mut fault = image.restore();
        assert_eq!(fault.actors.stop(a,StopKind::Panicked).unwrap().len(),1);
        fault.state[1] = 0;
        for _ in 0..2 {
            let mut w = image.restore();
            assert!(ready(&w));
            assert_eq!(*w.session.trace(),prefix);
            assert_eq!(finish(&mut w),ids);
            assert_eq!(w.session.finish().unwrap(),expected);
            assert_eq!(w.timers.schedule_after(1,(a,4,1)).unwrap(),3);
        }
    }
}

#[test]
fn control_survives_restore_and_stale_timer_cannot_cross_restart() {
    let (mut w,a,_) = setup(42);
    w.actors.stop(a,StopKind::Panicked).unwrap();
    let image = w.checkpoint_if(|s| s.actors.pending_control()==1).unwrap();
    drop(w);
    for _ in 0..2 {
        let mut s = image.restore();
        assert_eq!(s.actors.restart(a),Err(Fault::NoticePending));
        let Some(Event::Control(n)) = s.actors.next(&mut s.session).unwrap()
            else { panic!("expected CONTROL before DATA") };
        assert_eq!((n.child,n.supervisor,n.kind),(a,9,StopKind::Panicked));
        assert_eq!(s.actors.restart(a).unwrap().generation,1);
        deliver(&mut s);
        assert_eq!(s.state,[1,7,2,16]);
        let mut stale = 0;
        while let Some((_,(key,seq,amount))) = s.timers.pop_next(&mut s.session).unwrap() {
            let result = s.actors.send(key,(seq,amount));
            if key == a {
                assert_eq!(result.unwrap_err().reason,Rejection::Lifecycle(Fault::Stale));
                stale += 1;
            } else {
                result.unwrap();
            }
        }
        assert_eq!(stale,1);
        assert_eq!(s.actors.pending_data(),1);
    }
}

#[test]
fn restoring_does_not_replenish_decisions() {
    let mut w = World::new(1,1,1,9,1).unwrap();
    w.session.choose("first",&[1]).unwrap();
    let mut r = w.checkpoint_if(|_| true).unwrap().restore();
    assert_eq!(r.session.choose("second",&[2]),Err(Error::DecisionLimit));
}
