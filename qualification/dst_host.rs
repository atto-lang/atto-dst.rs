//! Test-only bridge over exact public Rust/Cranelift host components.
mod actor_adt_data_wire_v1;
mod actor_adt_mailbox_v1;
mod phase_locked_interval;
mod phase_locked_release;
mod virtual_timer_host;

use actor_adt_data_wire_v1::{encode as encode_value, Value};
use actor_adt_mailbox_v1::{Mailbox, PollOutcome, ReplayHead};
use atto_dst::{DecisionSource, Error, Session, Replay, Trace};
use atto_dst::explore::{explore, Summary};
use atto_dst::trace_binding::{self, Identity};
use virtual_timer_host::{Receipt, VirtualTimerHost};

const RESPONSE:u64=1;
const TIMEOUT:u64=2;

#[derive(Debug,Clone,PartialEq,Eq)]
struct Outcome { order:Vec<u64>, terminals:usize, winner:u64 }

struct Host {
    mailbox:Mailbox,
    clock:VirtualTimerHost,
    outcome:Outcome,
    faulty:bool,
}
impl Host {
    fn new(faulty:bool)->Self {
        let mut mailbox=Mailbox::new(1,15).unwrap();
        let ticket=mailbox.reserve(&encode_value(&Value::SomeOk(42)).unwrap()).unwrap();
        mailbox.commit(&ticket).unwrap();
        let mut clock=VirtualTimerHost::new(0,1).unwrap();
        assert_eq!(clock.arm_at(100),Ok(1));
        assert_eq!(clock.advance_to(100,&mut []),Ok(0));
        Self{mailbox,clock,outcome:Outcome{order:vec![],terminals:0,winner:0},faulty}
    }
    fn ready(&self)->Vec<u64>{
        let mut ready=Vec::new();
        match self.mailbox.replay_head(){
            ReplayHead::OpenEmpty=>{},
            ReplayHead::Message{serial:1,value:&Value::SomeOk(42)}=>ready.push(RESPONSE),
            other=>panic!("unexpected mailbox head: {other:?}"),
        }
        match self.clock.next_due_at(100).unwrap(){
            Some(Receipt{id:1,deadline_ns:100,observed_ns:100})=>ready.push(TIMEOUT),
            None=>assert_eq!(self.clock.pending(),0),
            _=>panic!("unexpected timer receipt"),
        }
        ready
    }
    fn execute(&mut self,choice:u64)->Result<(),Error>{
        if !self.ready().contains(&choice){return Err(Error::InvalidChoice);}
        match choice{
            RESPONSE=>assert_eq!(self.mailbox.replay_poll(ReplayHead::Message{serial:1,value:&Value::SomeOk(42)}),Ok(PollOutcome::Message(Value::SomeOk(42)))),
            TIMEOUT=>{let receipt=Receipt{id:1,deadline_ns:100,observed_ns:100};assert_eq!(self.clock.replay_one(100,receipt),Ok(receipt));}
            _=>return Err(Error::InvalidChoice),
        }
        if self.outcome.winner==0{self.outcome.winner=choice;self.outcome.terminals+=1;}
        else if self.faulty&&self.outcome.winner==TIMEOUT&&choice==RESPONSE{self.outcome.terminals+=1;}
        self.outcome.order.push(choice);
        Ok(())
    }
    // Fixture-specific canonical fields, not a generic runtime digest.
    fn observation(&self)->atto_dst::observe::Observation{
        let fields=[self.outcome.winner,self.outcome.terminals as u64,
            self.mailbox.stats().bytes as u64,self.clock.pending() as u64];
        let mut value=[0;32];
        for (i,field) in fields.into_iter().enumerate(){value[i*8..i*8+8].copy_from_slice(&field.to_le_bytes());}
        value
    }
}
impl atto_dst::observe::RuntimeAdapter for Host {
    type Fault=Error;
    fn boundary(&mut self)->Result<atto_dst::observe::Boundary,Error>{
        use atto_dst::observe::{Boundary,Terminal,TerminalKind};
        let options=self.ready();
        if options.is_empty(){
            assert_eq!(self.mailbox.stats().bytes,0);
            assert_eq!(self.clock.pending(),0);
            Ok(Boundary::Terminal(Terminal{time:self.clock.now_ns() as u64,
                kind:if self.outcome.terminals==1{TerminalKind::Pass}else{TerminalKind::Failure},
                state:self.observation()}))
        }else{
            Ok(Boundary::Ready{time:self.clock.now_ns() as u64,site:"host.request-race.v1".into(),options})
        }
    }
    fn dispatch(&mut self,choice:u64)->Result<atto_dst::observe::Observation,Error>{
        self.execute(choice)?;
        Ok(self.observation())
    }
}

fn run<S:DecisionSource>(s:&mut Session<S>,faulty:bool)->Result<Outcome,Error>{
    let mut host=Host::new(faulty);
    loop{
        let ready=host.ready();
        if ready.is_empty(){break;}
        let choice=s.choose("host.request-race.v1",&ready)?;
        host.execute(choice)?;
    }
    assert_eq!(host.mailbox.stats().bytes,0);
    assert_eq!(host.clock.pending(),0);
    Ok(host.outcome)
}

fn identity()->Identity{
    // Fixture markers only: not computed provenance or authentication.
    Identity{workload:[1;32],contract:[2;32],initial_state:[3;32],configuration:[4;32]}
}
fn replay(trace:&Trace,faulty:bool)->Outcome{
    let bytes=trace_binding::encode(&identity(),trace).unwrap();
    let mut s=Session::new(trace_binding::replay_for(&bytes,&identity()).unwrap(),2);
    let out=run(&mut s,faulty).unwrap();
    assert_eq!(s.finish().unwrap(),*trace);
    out
}

#[test]
fn actual_host_race_exhaustion_and_bound_replay(){
    for faulty in [false,true]{
        let mut seen=Vec::new();
        let result=explore(2,2,|s|run(s,faulty),|trace,out|{
            assert_eq!(out.order.len(),2);
            assert_eq!(out.terminals,if faulty&&out.winner==TIMEOUT{2}else{1});
            for _ in 0..2{assert_eq!(replay(trace,faulty),*out);}
            if out.terminals==2 {
                let repaired=replay(trace,false);
                assert_eq!(repaired.order,out.order);
                assert_eq!(repaired.terminals,1);
                // Decision replay alone is insufficient: the observed outcome differs.
                assert_ne!(&repaired,out);
            }
            seen.push(out.order.clone());
        }).unwrap();
        assert_eq!(result,Summary{runs:2,complete:true});
        assert_eq!(seen,vec![vec![RESPONSE,TIMEOUT],vec![TIMEOUT,RESPONSE]]);
    }
    println!("DST_HOST_RACE_PASS orders=2 variants=2 strict_replays=8");
}
#[test]
fn divergence_and_budget_reject_before_dispatch(){
    let trace=Trace{version:atto_dst::TRACE_VERSION,decisions:vec![]};
    let mut s=Session::new(Replay::new(trace).unwrap(),2);
    assert_eq!(run(&mut s,true),Err(Error::ReplayExhausted));
    assert_eq!(s.finish(),Err(Error::ReplayExhausted));
    let mut s=Session::new(atto_dst::Seeded::new(0),0);
    assert_eq!(run(&mut s,true),Err(Error::DecisionLimit));
    assert!(s.trace().decisions.is_empty());
}

#[test]
fn actual_host_observation_receipts_reject_repaired_failure(){
    use atto_dst::observe::{capture,verify,RunError,TerminalKind};
    for faulty in [false,true]{
        let mut count=0;
        let summary=explore(2,2,|s|run(s,faulty),|trace,out|{
            let mut original=Host::new(faulty);
            let receipt=capture(&mut original,Replay::new(trace.clone()).unwrap(),2).unwrap();
            assert_eq!(&original.outcome,out);
            assert_eq!(receipt.trace,*trace);
            assert_eq!(receipt.terminal.kind,if out.terminals==2{TerminalKind::Failure}else{TerminalKind::Pass});
            for _ in 0..2{verify(&mut Host::new(faulty),&receipt).unwrap();}
            if out.terminals==2{
                let mut repaired=Host::new(false);
                assert_eq!(verify(&mut repaired,&receipt),Err(RunError::Observation{step:1}));
                assert_eq!(repaired.outcome.terminals,1);
            }
            let mut modified=receipt.clone();
            for step in &mut modified.steps{step.time+=1;}
            modified.terminal.time+=1;
            let mut fresh=Host::new(faulty);
            assert_eq!(verify(&mut fresh,&modified),Err(RunError::BoundaryTime{step:0}));
            assert!(fresh.outcome.order.is_empty());
            count+=1;
        }).unwrap();
        assert_eq!(summary,Summary{runs:2,complete:true});assert_eq!(count,2);
    }
    println!("DST_HOST_OBSERVATION_PASS orders=2 variants=2 strict_receipts=8");
}
