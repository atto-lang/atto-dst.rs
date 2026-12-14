use atto_dst::lifecycle::{ActorKey,Fault,Lifecycle,Notice,StopKind};
#[test]
fn terminal_notice_once_and_restart_rejects_stale_generation(){
 let mut l=Lifecycle::new(1);let a=l.register(7,99).unwrap();
 assert_eq!(l.admit(a),Ok(()));
 l.stop(a,StopKind::Panicked).unwrap();
 assert_eq!(l.admit(a),Err(Fault::NotRunning));
 assert_eq!(l.stop(a,StopKind::Cancelled),Err(Fault::NotRunning));
 assert_eq!(l.restart(a),Err(Fault::NoticePending));
 assert_eq!(l.pop_control(),Some(Notice{child:a,supervisor:99,kind:StopKind::Panicked}));
 assert_eq!(l.pop_control(),None);
 let b=l.restart(a).unwrap();
 assert_eq!(b,ActorKey{slot:7,generation:1});
 assert_eq!(l.admit(a),Err(Fault::Stale));
 assert_eq!(l.stop(a,StopKind::Panicked),Err(Fault::Stale));
 assert_eq!(l.admit(b),Ok(()));
}
#[test]
fn all_registered_children_have_reserved_control_capacity(){
 let mut l=Lifecycle::new(2);let a=l.register(1,8).unwrap();let b=l.register(2,8).unwrap();
 assert_eq!(l.register(3,8),Err(Fault::Full));
 assert_eq!(l.register(1,9),Err(Fault::Duplicate));
 l.stop(a,StopKind::Cancelled).unwrap();l.stop(b,StopKind::Panicked).unwrap();
 assert_eq!(l.pending_control(),2);
 assert_eq!(l.pop_control().unwrap().child,a);
 assert_eq!(l.pop_control().unwrap().child,b);
 assert_eq!(l.pending_control(),0);
 let c=l.restart(a).unwrap();l.stop(c,StopKind::Cancelled).unwrap();
 assert_eq!(l.pop_control().unwrap().child,c);
}
#[test]
fn unknown_and_future_keys_do_not_mutate(){
 let mut l=Lifecycle::new(1);let a=l.register(5,1).unwrap();
 let future=ActorKey{slot:5,generation:2};let unknown=ActorKey{slot:6,generation:0};
 assert_eq!(l.stop(future,StopKind::Cancelled),Err(Fault::Stale));
 assert_eq!(l.restart(unknown),Err(Fault::Unknown));
 assert_eq!(l.pending_control(),0);assert_eq!(l.admit(a),Ok(()));
}
