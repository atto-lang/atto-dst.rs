//! Find the shortest reproducing prefix of one recorded trace.
//! This does not delete arbitrary decisions or claim global schedule minimality.
use crate::{Error,Replay,Session,Trace,trace_codec::{self,CodecError}};
pub const MAX_TRIALS:usize=10_000;
#[derive(Debug,PartialEq,Eq)]
pub enum MinimizeError { InvalidBudget, InvalidTrace(CodecError), OriginalNotReproduced, Trial(Error) }
#[derive(Debug,PartialEq,Eq)]
pub struct ResultTrace {pub trace:Trace,pub trials:usize,pub shortest_prefix:bool}

fn mismatch(e:&Error)->bool{
    matches!(e,Error::ReplayExhausted|Error::ReplayDiverged{..}|Error::ReplayTrailing{..})
}
fn trial<F:Eq>(trace:&Trace,expected:&F,run:&mut impl FnMut(&mut Session<Replay>)->Result<Option<F>,Error>)->Result<bool,MinimizeError>{
    let mut session=Session::new(Replay::new(trace.clone()).map_err(MinimizeError::Trial)?,crate::trace_codec::MAX_TRACE_DECISIONS);
    let outcome=run(&mut session);
    match outcome{
        Err(e) if mismatch(&e)=>Ok(false),
        Err(e)=>Err(MinimizeError::Trial(e)),
        Ok(outcome)=>match session.finish(){
            Ok(_)=>Ok(outcome.as_ref()==Some(expected)),
            Err(e) if mismatch(&e)=>Ok(false),
            Err(e)=>Err(MinimizeError::Trial(e)),
        }
    }
}

/// Each invocation of run must construct fresh equivalent state and report an
/// explicit failure signature as data. A candidate is accepted only after strict
/// replay finish; provider divergence/exhaustion is not a reproducing failure.
/// First verify the original, then try prefixes in ascending length order.
/// A budget-limited result returns the verified original, not a false minimum.
pub fn shortest_prefix<F:Eq>(original:&Trace,expected:&F,max_trials:usize,mut run:impl FnMut(&mut Session<Replay>)->Result<Option<F>,Error>)->Result<ResultTrace,MinimizeError>{
    if max_trials==0||max_trials>MAX_TRIALS{return Err(MinimizeError::InvalidBudget);}
    trace_codec::encode(original).map_err(MinimizeError::InvalidTrace)?;
    if !trial(original,expected,&mut run)?{return Err(MinimizeError::OriginalNotReproduced);}
    let mut trials=1;
    for n in 0..original.decisions.len(){
        if trials==max_trials{return Ok(ResultTrace{trace:original.clone(),trials,shortest_prefix:false});}
        let candidate=Trace{version:original.version,decisions:original.decisions[..n].to_vec()};
        trials+=1;
        if trial(&candidate,expected,&mut run)?{return Ok(ResultTrace{trace:candidate,trials,shortest_prefix:true});}
    }
    Ok(ResultTrace{trace:original.clone(),trials,shortest_prefix:true})
}
