use atto_dst::{Error,Seeded};
use atto_dst::observe::{capture,verify,Boundary,Observation,Receipt,RunError,RuntimeAdapter,Terminal,TerminalKind};

#[derive(Default)]
struct Mock{calls:usize,dispatched:usize,time_delta:u64,observation_delta:u8,terminal_delta:u8,wrong_site:bool,early:bool,extra:bool,fail_dispatch:bool,reverse:bool}
impl RuntimeAdapter for Mock{
 type Fault=&'static str;
 fn boundary(&mut self)->Result<Boundary,Self::Fault>{
  self.calls+=1;
  let end=if self.early{1}else if self.extra{3}else{2};
  if self.dispatched>=end{return Ok(Boundary::Terminal(Terminal{time:3,kind:TerminalKind::Failure,state:[self.terminal_delta;32]}));}
  let time=if self.reverse&&self.dispatched==1{0}else{1+self.dispatched as u64+self.time_delta};
  Ok(Boundary::Ready{time,site:if self.wrong_site{"wrong".into()}else{"ready".into()},options:vec![1,2]})
 }
 fn dispatch(&mut self,selected:u64)->Result<Observation,Self::Fault>{
  if self.fail_dispatch{return Err("dispatch failure");}
  self.dispatched+=1;Ok([selected as u8^self.observation_delta;32])
 }
}
fn fixture()->Receipt{capture(&mut Mock::default(),Seeded::new(0),2).unwrap()}
#[test]
fn matching_receipt_and_failure_status(){
 let expected=fixture();assert_eq!(expected.terminal.kind,TerminalKind::Failure);
 let mut m=Mock::default();verify(&mut m,&expected).unwrap();assert_eq!((m.calls,m.dispatched),(3,2));
}
#[test]
fn invalid_receipt_denies_before_runtime(){
 let mut expected=fixture();expected.steps.pop();let mut m=Mock::default();
 assert_eq!(verify(&mut m,&expected),Err(RunError::InvalidReceipt));assert_eq!(m.calls,0);
 let mut expected=fixture();expected.steps[0].time=4;
 assert_eq!(verify(&mut m,&expected),Err(RunError::InvalidReceipt));assert_eq!(m.calls,0);
}
#[test]
fn mismatches_stop_at_first_boundary_or_observation(){
 let e=fixture();let mut m=Mock{time_delta:1,..Default::default()};
 assert_eq!(verify(&mut m,&e),Err(RunError::BoundaryTime{step:0}));assert_eq!(m.dispatched,0);
 let mut m=Mock{wrong_site:true,..Default::default()};
 assert_eq!(verify(&mut m,&e),Err(RunError::Trace(Error::ReplayDiverged{index:0})));assert_eq!(m.dispatched,0);
 let mut m=Mock{observation_delta:1,..Default::default()};
 assert_eq!(verify(&mut m,&e),Err(RunError::Observation{step:0}));assert_eq!(m.dispatched,1);
 let mut m=Mock{terminal_delta:1,..Default::default()};
 assert_eq!(verify(&mut m,&e),Err(RunError::TerminalMismatch));assert_eq!(m.dispatched,2);
}
#[test]
fn extra_and_missing_steps_fail_closed(){
 let e=fixture();let mut m=Mock{early:true,..Default::default()};
 assert_eq!(verify(&mut m,&e),Err(RunError::Trace(Error::ReplayTrailing{remaining:1})));assert_eq!(m.dispatched,1);
 let mut m=Mock{extra:true,..Default::default()};
 assert_eq!(verify(&mut m,&e),Err(RunError::Trace(Error::ReplayExhausted)));assert_eq!(m.dispatched,2);
}
#[test]
fn capture_limits_and_adapter_failures_are_not_terminal_results(){
 let mut m=Mock::default();assert_eq!(capture(&mut m,Seeded::new(0),0),Err(RunError::Trace(Error::DecisionLimit)));assert_eq!(m.dispatched,0);
 let mut m=Mock{reverse:true,..Default::default()};assert_eq!(capture(&mut m,Seeded::new(0),2),Err(RunError::TimeReversal));assert_eq!(m.dispatched,1);
 let mut m=Mock{fail_dispatch:true,..Default::default()};assert_eq!(capture(&mut m,Seeded::new(0),2),Err(RunError::Adapter("dispatch failure")));assert_eq!(m.dispatched,0);
}
