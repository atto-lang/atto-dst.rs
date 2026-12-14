use atto_dst::{Decision,Error,Replay,Session,Trace,TRACE_VERSION};
use atto_dst::minimize::{shortest_prefix,MinimizeError,MAX_TRIALS};
fn trace(n:usize)->Trace{Trace{version:TRACE_VERSION,decisions:(0..n).map(|i|Decision{site:format!("step/{i}"),options:vec![1],selected:1}).collect()}}
#[test]
fn budget_and_exact_replay_contract(){
 let t=trace(2);
 let run=|s:&mut Session<Replay>|{s.choose("step/0",&[1])?;s.choose("step/1",&[1])?;Ok(Some("failure"))};
 assert_eq!(shortest_prefix(&t,&"failure",0,run),Err(MinimizeError::InvalidBudget));
 assert_eq!(shortest_prefix(&t,&"failure",MAX_TRIALS+1,run),Err(MinimizeError::InvalidBudget));
 let partial=shortest_prefix(&t,&"failure",1,run).unwrap();assert!(!partial.shortest_prefix);assert_eq!(partial.trace,t);
 let full=shortest_prefix(&t,&"failure",3,run).unwrap();assert!(full.shortest_prefix);assert_eq!(full.trace,t);
}
#[test]
fn wrong_failure_or_swallowed_divergence_cannot_qualify(){
 let t=trace(1);
 assert_eq!(shortest_prefix(&t,&"expected",2,|s|{s.choose("step/0",&[1])?;Ok(Some("other"))}),Err(MinimizeError::OriginalNotReproduced));
 assert_eq!(shortest_prefix(&t,&"expected",2,|s|{let _=s.choose("wrong",&[1]);Ok(Some("expected"))}),Err(MinimizeError::OriginalNotReproduced));
 assert_eq!(shortest_prefix(&t,&"expected",2,|_|Ok(Some("expected"))),Err(MinimizeError::OriginalNotReproduced));
}
#[test]
fn zero_decision_failure_is_minimal(){
 let t=trace(0);let m=shortest_prefix(&t,&7,1,|_|Ok(Some(7))).unwrap();assert!(m.shortest_prefix);assert_eq!(m.trials,1);
}
#[test]
fn infrastructure_errors_are_not_failure_signatures(){
 let t=trace(1);assert_eq!(shortest_prefix(&t,&1,2,|_|Err(Error::Overflow)),Err(MinimizeError::Trial(Error::Overflow)));
}
