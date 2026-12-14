//! Bounded failure schedule simplification with strict confirmation.
use crate::{DecisionSource,Error,Replay,Session,Trace,trace_codec::{self,CodecError}};
pub const MAX_TRIALS:usize=10_000;
#[derive(Debug,PartialEq,Eq)]
pub enum MinimizeError { InvalidBudget, InvalidTrace(CodecError), OriginalNotReproduced, ConfirmationFailed, Trial(Error) }
#[derive(Debug,PartialEq,Eq)]
pub struct ResultTrace {pub trace:Trace,pub trials:usize,pub complete:bool}

/// Opaque trial decision provider. In candidate mode it follows a checked
/// prefix then chooses the lowest eligible ID; strict mode never invents
/// decisions. Every accepted candidate is replayed again in strict mode.
pub struct TrialSource { replay:Replay, remaining:usize, suffix:bool }
impl DecisionSource for TrialSource {
    fn choose(&mut self,site:&str,options:&[u64])->Result<u64,Error>{
        if self.remaining!=0||!self.suffix{
            let selected=self.replay.choose(site,options)?;
            if self.remaining!=0{self.remaining-=1;}
            Ok(selected)
        }else{options.first().copied().ok_or(Error::EmptyOptions)}
    }
    fn finish(&self)->Result<(),Error>{self.replay.finish()}
}
fn mismatch(e:&Error)->bool{
    matches!(e,Error::ReplayExhausted|Error::ReplayDiverged{..}|Error::ReplayTrailing{..})
}
fn trial<F:Eq>(trace:&Trace,suffix:bool,expected:&F,run:&mut impl FnMut(&mut Session<TrialSource>)->Result<Option<F>,Error>)->Result<Option<Trace>,MinimizeError>{
    let source=TrialSource{replay:Replay::new(trace.clone()).map_err(MinimizeError::Trial)?,remaining:trace.decisions.len(),suffix};
    let mut session=Session::new(source,crate::trace_codec::MAX_TRACE_DECISIONS);
    match run(&mut session){
        Err(e) if mismatch(&e)=>Ok(None),
        Err(e)=>Err(MinimizeError::Trial(e)),
        Ok(outcome)=>match session.finish(){
            Ok(recorded) if outcome.as_ref()==Some(expected)=>Ok(Some(recorded)),
            Ok(_)=>Ok(None),
            Err(e) if mismatch(&e)=>Ok(None),
            Err(e)=>Err(MinimizeError::Trial(e)),
        }
    }
}

/// Reproduce the original, then try each proper prefix of the original
/// followed by deterministic minimum choices. Keep only strictly shorter
/// traces with matching failure signature and independent strict confirmation.
/// complete means this finite candidate family was exhausted (or length zero),
/// not global optimality. Every run must construct fresh equivalent state.
pub fn simplify<F:Eq>(original:&Trace,expected:&F,max_trials:usize,mut run:impl FnMut(&mut Session<TrialSource>)->Result<Option<F>,Error>)->Result<ResultTrace,MinimizeError>{
    if max_trials==0||max_trials>MAX_TRIALS{return Err(MinimizeError::InvalidBudget);}
    trace_codec::encode(original).map_err(MinimizeError::InvalidTrace)?;
    if trial(original,false,expected,&mut run)?.is_none(){return Err(MinimizeError::OriginalNotReproduced);}
    let mut best=original.clone();
    let mut trials=1;
    for n in 0..original.decisions.len(){
        if best.decisions.is_empty(){break;}
        if trials==max_trials{return Ok(ResultTrace{trace:best,trials,complete:false});}
        let prefix=Trace{version:original.version,decisions:original.decisions[..n].to_vec()};
        trials+=1;
        if let Some(candidate)=trial(&prefix,true,expected,&mut run)?{
            if candidate.decisions.len()>=best.decisions.len(){continue;}
            if trials==max_trials{return Ok(ResultTrace{trace:best,trials,complete:false});}
            trials+=1;
            if trial(&candidate,false,expected,&mut run)?.is_none(){return Err(MinimizeError::ConfirmationFailed);}
            best=candidate;
        }
    }
    Ok(ResultTrace{trace:best,trials,complete:true})
}
