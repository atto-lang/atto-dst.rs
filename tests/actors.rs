use atto_dst::{Actors, Error, Replay, Seeded, Session};
use atto_dst::actors::{Event,Rejection};
use atto_dst::lifecycle::{Fault,StopKind};
#[test]
fn control_precedes_data_and_old_generation_cannot_send(){
 let mut a=Actors::new(2,2,3).unwrap();let old=a.register(1,9).unwrap();let peer=a.register(2,9).unwrap();
 a.send(old,10).unwrap();a.send(old,11).unwrap();a.send(peer,20).unwrap();
 let retired=a.stop(old,StopKind::Panicked).unwrap();
 assert_eq!(retired.iter().map(|x|x.payload).collect::<Vec<_>>(),vec![10,11]);
 assert_eq!(a.pending_data(),1);assert_eq!(a.restart(old),Err(Fault::NoticePending));
 let mut s=Session::new(Seeded::new(3),3);
 assert!(matches!(a.next(&mut s).unwrap(),Some(Event::Control(n)) if n.child==old&&n.supervisor==9));
 let new=a.restart(old).unwrap();assert_eq!(a.send(old,12).unwrap_err().reason,Rejection::Lifecycle(Fault::Stale));
 assert_eq!(a.send(new,13).unwrap(),3);
 let mut got=Vec::new();while let Some(Event::Data{recipient,envelope})=a.next(&mut s).unwrap(){got.push((recipient,envelope.payload));}
 assert_eq!(got.len(),2);assert!(got.contains(&(peer,20)));assert!(got.contains(&(new,13)));s.finish().unwrap();
}
#[test]
fn failed_control_choice_cannot_consume_or_fall_through(){
 let mut a=Actors::new(2,1,2).unwrap();let old=a.register(1,8).unwrap();let peer=a.register(2,8).unwrap();
 a.send(peer,4).unwrap();a.stop(old,StopKind::Cancelled).unwrap();
 let mut s=Session::new(Seeded::new(0),0);
 assert_eq!(a.next(&mut s),Err(Error::DecisionLimit));assert_eq!(a.pending_control(),1);assert_eq!(a.pending_data(),1);
 assert_eq!(a.restart(old),Err(Fault::NoticePending));
 let mut s=Session::new(Seeded::new(0),2);assert!(matches!(a.next(&mut s).unwrap(),Some(Event::Control(_))));
 assert!(matches!(a.next(&mut s).unwrap(),Some(Event::Data{..})));s.finish().unwrap();
}
#[test]
fn replay_detects_terminal_kind_mismatch(){
 let mut a=Actors::<()>::new(1,1,1).unwrap();let k=a.register(1,2).unwrap();
 a.stop(k,StopKind::Panicked).unwrap();let mut s=Session::new(Seeded::new(0),1);
 a.next(&mut s).unwrap();let trace=s.finish().unwrap();
 let mut a=Actors::<()>::new(1,1,1).unwrap();let k=a.register(1,2).unwrap();
 a.stop(k,StopKind::Cancelled).unwrap();let mut s=Session::new(Replay::new(trace).unwrap(),1);
 assert_eq!(a.next(&mut s),Err(Error::ReplayDiverged{index:0}));assert_eq!(a.pending_control(),1);
}
