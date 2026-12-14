//! In-memory receipt checking for cooperative runtime adapters.
//! Observations are caller-defined fixed-width canonical values, not authenticated hashes.
use crate::{DecisionSource,Error,Replay,Session,Trace,trace_codec::{self,CodecError,MAX_TRACE_DECISIONS}};

pub type Observation=[u8;32];
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum TerminalKind { Pass, Failure }
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Terminal {pub time:u64,pub kind:TerminalKind,pub state:Observation}
#[derive(Debug,Clone,PartialEq,Eq)]
pub enum Boundary {Ready{time:u64,site:String,options:Vec<u64>},Terminal(Terminal)}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct StepObservation {pub time:u64,pub value:Observation}
#[derive(Debug,Clone,PartialEq,Eq)]
pub struct Receipt {pub trace:Trace,pub steps:Vec<StepObservation>,pub terminal:Terminal}

pub trait RuntimeAdapter {
    type Fault;
    /// Inspect a boundary without advancing logical time or dispatching work.
    fn boundary(&mut self)->Result<Boundary,Self::Fault>;
    /// Execute exactly one selected eligible action; return canonical observation.
    fn dispatch(&mut self,selected:u64)->Result<Observation,Self::Fault>;
}
#[derive(Debug,PartialEq,Eq)]
pub enum RunError<E>{
    Adapter(E), Trace(Error), Codec(CodecError), InvalidReceipt,
    TimeReversal, BoundaryTime{step:usize}, Observation{step:usize}, TerminalMismatch,
}
fn monotonic<E>(previous:Option<u64>,now:u64)->Result<(),RunError<E>>{
    if previous.is_some_and(|p|now<p){Err(RunError::TimeReversal)}else{Ok(())}
}

/// Capture a fresh run; terminal observation and strict provider finish are mandatory.
pub fn capture<A:RuntimeAdapter,S:DecisionSource>(adapter:&mut A,source:S,limit:usize)->Result<Receipt,RunError<A::Fault>>{
    let mut s=Session::new(source,limit.min(MAX_TRACE_DECISIONS));
    let mut steps=Vec::new();
    loop{
        let previous=steps.last().map(|x:&StepObservation|x.time);
        match adapter.boundary().map_err(RunError::Adapter)?{
            Boundary::Ready{time,site,options}=>{
                monotonic(previous,time)?;
                let selected=s.choose(&site,&options).map_err(RunError::Trace)?;
                let value=adapter.dispatch(selected).map_err(RunError::Adapter)?;
                steps.push(StepObservation{time,value});
            }
            Boundary::Terminal(terminal)=>{
                monotonic(previous,terminal.time)?;
                let trace=s.finish().map_err(RunError::Trace)?;
                return Ok(Receipt{trace,steps,terminal});
            }
        }
    }
}

/// Validate trusted receipt shape before contacting a fresh runtime.
/// Compare logical boundary time before dispatch, the exact choice via Replay,
/// and observation immediately afterwards. No further dispatch on mismatch.
/// Runtime state may already have changed when a post-dispatch mismatch occurs.
pub fn verify<A:RuntimeAdapter>(adapter:&mut A,expected:&Receipt)->Result<(),RunError<A::Fault>>{
    trace_codec::encode(&expected.trace).map_err(RunError::Codec)?;
    if expected.steps.len()!=expected.trace.decisions.len()
        || expected.steps.windows(2).any(|x|x[0].time>x[1].time)
        || expected.steps.last().is_some_and(|x|x.time>expected.terminal.time){
        return Err(RunError::InvalidReceipt);
    }
    let mut s=Session::new(Replay::new(expected.trace.clone()).map_err(RunError::Trace)?,MAX_TRACE_DECISIONS);
    let mut index=0;
    loop {
        match adapter.boundary().map_err(RunError::Adapter)?{
            Boundary::Ready{time,site,options}=>{
                let observation=expected.steps.get(index).ok_or(RunError::Trace(Error::ReplayExhausted))?;
                if time!=observation.time{return Err(RunError::BoundaryTime{step:index});}
                let selected=s.choose(&site,&options).map_err(RunError::Trace)?;
                let value=adapter.dispatch(selected).map_err(RunError::Adapter)?;
                if value!=observation.value{return Err(RunError::Observation{step:index});}
                index+=1;
            }
            Boundary::Terminal(terminal)=>{
                s.finish().map_err(RunError::Trace)?;
                if terminal!=expected.terminal{return Err(RunError::TerminalMismatch);}
                return Ok(());
            }
        }
    }
}
