use atto_dst::{Decision,Error,Session,Trace,TRACE_VERSION};
use atto_dst::minimize::{simplify,MinimizeError,TrialSource,MAX_TRIALS};
fn trace(n:usize)->Trace{Trace{version:TRACE_VERSION,decisions:(0..n).map(|i|Decision{site:format!("step/{i}"),options:vec![1],selected:1}).collect()}}
#[test]
fn budget_and_exact_replay_contract(){
 let t=trace(2);
 let run=|s:&mut Session<TrialSource>|{s.choose("step/0",&[1])?;s.choose("step/1",&[1])?;Ok(Some("failure"))};
 assert_eq!(simplify(&t,&"failure",0,run),Err(MinimizeError::InvalidBudget));
 assert_eq!(simplify(&t,&"failure",MAX_TRIALS+1,run),Err(MinimizeError::InvalidBudget));
 let partial=simplify(&t,&"failure",1,run).unwrap();assert!(!partial.complete);assert_eq!(partial.trace,t);
 let full=simplify(&t,&"failure",3,run).unwrap();assert!(full.complete);assert_eq!(full.trace,t);
}
#[test]
fn actually_shortens_a_failure_and_confirms_strictly(){
 let mut t=trace(2);t.decisions[0].options=vec![1,2];t.decisions[0].selected=2;
 let run=|s:&mut Session<TrialSource>|{if s.choose("step/0",&[1,2])?==2{s.choose("step/1",&[1])?;}Ok(Some(42))};
 let incomplete=simplify(&t,&42,2,run).unwrap();assert!(!incomplete.complete);assert_eq!(incomplete.trace,t);
 let m=simplify(&t,&42,4,run).unwrap();assert!(m.complete);assert_eq!(m.trace.decisions.len(),1);assert_eq!(m.trace.decisions[0].selected,1);assert_eq!(m.trials,4);
}
#[test]
fn wrong_failure_or_swallowed_divergence_cannot_qualify(){
 let t=trace(1);
 assert_eq!(simplify(&t,&"expected",2,|s|{s.choose("step/0",&[1])?;Ok(Some("other"))}),Err(MinimizeError::OriginalNotReproduced));
 assert_eq!(simplify(&t,&"expected",2,|s|{let _=s.choose("wrong",&[1]);Ok(Some("expected"))}),Err(MinimizeError::OriginalNotReproduced));
 assert_eq!(simplify(&t,&"expected",2,|_|Ok(Some("expected"))),Err(MinimizeError::OriginalNotReproduced));
}
#[test]
fn flaky_candidate_is_never_returned(){
 let mut t=trace(2);t.decisions[0].options=vec![1,2];t.decisions[0].selected=2;
 let mut runs=0;
 assert_eq!(simplify(&t,&42,4,|s|{runs+=1;if s.choose("step/0",&[1,2])?==2{s.choose("step/1",&[1])?;}Ok(Some(if runs==3{0}else{42}))}),Err(MinimizeError::ConfirmationFailed));
}
#[test]
fn zero_decision_failure_is_minimal(){
 let t=trace(0);let m=simplify(&t,&7,1,|_|Ok(Some(7))).unwrap();assert!(m.complete);assert_eq!(m.trials,1);
}
#[test]
fn infrastructure_errors_are_not_failure_signatures(){
 let t=trace(1);assert_eq!(simplify(&t,&1,2,|_|Err(Error::Overflow)),Err(MinimizeError::Trial(Error::Overflow)));
}
