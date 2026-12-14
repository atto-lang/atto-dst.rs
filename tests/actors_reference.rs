use atto_dst::{Actors,DecisionSource,Error,Session};
use atto_dst::actors::{Event,Rejection};
use atto_dst::lifecycle::{ActorKey,Fault,StopKind};
use atto_dst::mailbox::Admission;
struct Pick(bool);
impl DecisionSource for Pick {
 fn choose(&mut self,_:&str,o:&[u64])->Result<u64,Error>{Ok(if self.0 {o[o.len()-1]} else {o[0]})}
}
fn check(mut code:usize){
 let mut a=Actors::new(2,2,3).unwrap();
 let mut keys=[a.register(0,9).unwrap(),a.register(1,9).unwrap()];
 let mut phase=[0u8;2];
 let mut q:Vec<(u64,ActorKey,u64)>=Vec::new();
 let mut control:Vec<ActorKey>=Vec::new();
 let mut next_id=0;
 for payload in 0..5u64{
  let op=code%9;code/=9;
  let actor=op%2;let k=keys[actor];
  match op{
   0|1=>{
    let result=a.send(k,payload);
    if phase[actor]!=0{assert_eq!(result.unwrap_err().reason,Rejection::Lifecycle(Fault::NotRunning));}
    else if q.len()==3||q.iter().filter(|e|e.1==k).count()==2{assert_eq!(result.unwrap_err().reason,Rejection::Mailbox(Admission::Full));}
    else{assert_eq!(result.unwrap(),next_id);q.push((next_id,k,payload));next_id+=1;}
   }
   2|3=>{
    let result=a.stop(k,StopKind::Cancelled);
    if phase[actor]!=0{assert_eq!(result.unwrap_err(),Fault::NotRunning);}
    else{
     let expected:Vec<_>=q.iter().filter(|e|e.1==k).map(|e|(e.0,e.2)).collect();
     let actual:Vec<_>=result.unwrap().into_iter().map(|e|(e.id,e.payload)).collect();
     assert_eq!(actual,expected);q.retain(|e|e.1!=k);phase[actor]=1;control.push(k);
    }
   }
   4|5=>{
    let result=a.restart(k);
    match phase[actor]{
     0=>assert_eq!(result,Err(Fault::NotRunning)),
     1=>assert_eq!(result,Err(Fault::NoticePending)),
     _=>{let new=result.unwrap();assert_eq!(new.generation,k.generation+1);keys[actor]=new;phase[actor]=0;assert_eq!(a.send(k,payload).unwrap_err().reason,Rejection::Lifecycle(Fault::Stale));}
    }
   }
   6|7|8=>{
    let mut s=Session::new(Pick(op==7),if op==8 {0} else {1});
    let result=a.next(&mut s);
    if op==8&&(!control.is_empty()||!q.is_empty()){assert_eq!(result,Err(Error::DecisionLimit));}
    else if !control.is_empty(){
     let k=control.remove(0);assert!(matches!(result.unwrap(),Some(Event::Control(n)) if n.child==k&&n.supervisor==9));phase[k.slot as usize]=2;
    }else if !q.is_empty(){
     let position=if op==7 {q.iter().enumerate().filter(|(i,e)| !q[..*i].iter().any(|prior|prior.1==e.1)).map(|(i,_)|i).last().unwrap()} else {0};
     let (id,k,p)=q.remove(position);assert!(matches!(result.unwrap(),Some(Event::Data{recipient,envelope}) if recipient==k&&envelope.id==id&&envelope.payload==p));
    }else{assert_eq!(result.unwrap(),None);}
   }
   _=>unreachable!()
  }
  assert_eq!(a.pending_data(),q.len());assert_eq!(a.pending_control(),control.len());
 }
}
#[test]
fn exhaustive_mixed_lifecycle_mailbox_prefixes(){
 for code in 0..9usize.pow(5){check(code);}
}
