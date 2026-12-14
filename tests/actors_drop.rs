use atto_dst::{Actors,Seeded,Session};
use atto_dst::actors::{Event,Rejection};
use atto_dst::lifecycle::{Fault,StopKind};
use atto_dst::mailbox::Admission;
use std::{cell::RefCell,rc::Rc};

#[derive(Debug)]
struct Payload { id:usize, drops:Rc<RefCell<Vec<usize>>> }
impl Drop for Payload {
    fn drop(&mut self){self.drops.borrow_mut()[self.id]+=1;}
}
#[test]
fn payload_ownership_survives_rejection_retirement_delivery_and_model_drop(){
 let counts=Rc::new(RefCell::new(vec![0;6]));
 let make=|id|Payload{id,drops:Rc::clone(&counts)};
 let mut a=Actors::new(2,2,3).unwrap();
 let k=a.register(1,9).unwrap();let peer=a.register(2,9).unwrap();
 a.send(k,make(0)).unwrap();a.send(k,make(1)).unwrap();
 let rejected=a.send(k,make(2)).unwrap_err();
 assert_eq!(rejected.reason,Rejection::Mailbox(Admission::Full));
 assert_eq!(*counts.borrow(),vec![0;6]);drop(rejected);
 a.send(peer,make(3)).unwrap();
 let retired=a.stop(k,StopKind::Panicked).unwrap();
 assert_eq!(retired.len(),2);assert_eq!(*counts.borrow(),vec![0,0,1,0,0,0]);
 drop(retired);assert_eq!(*counts.borrow(),vec![1,1,1,0,0,0]);
 let mut session=Session::new(Seeded::new(0),2);
 assert!(matches!(a.next(&mut session).unwrap(),Some(Event::Control(_))));
 let next=a.restart(k).unwrap();
 let rejected=a.send(k,make(4)).unwrap_err();
 assert_eq!(rejected.reason,Rejection::Lifecycle(Fault::Stale));drop(rejected);
 let delivered=a.next(&mut session).unwrap().unwrap();
 assert!(matches!(&delivered,Event::Data{recipient,..} if *recipient==peer));
 assert_eq!(counts.borrow()[3],0);drop(delivered);
 a.send(next,make(5)).unwrap();session.finish().unwrap();
 assert_eq!(*counts.borrow(),vec![1,1,1,1,1,0]);
 drop(a);assert_eq!(*counts.borrow(),vec![1;6]);
}
