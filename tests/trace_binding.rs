use atto_dst::{Seeded,Session,trace_binding::{self,Identity,BindingError,MAX_BOUND_BYTES}};
fn identity()->Identity {Identity{workload:[1;32],contract:[2;32],initial_state:[3;32],configuration:[4;32]}}
#[test]
fn canonical_envelope_and_replay(){
 let i=identity();let mut s=Session::new(Seeded::new(0),1);
 let selected=s.choose("actor.delivery.v1",&[1,2]).unwrap();
 let trace=s.finish().unwrap();let bytes=trace_binding::encode(&i,&trace).unwrap();
 assert_eq!(&bytes[..8],b"ATTOBND\0");assert_eq!(&bytes[8..12],&1u32.to_le_bytes());
 assert_eq!(&bytes[12..44],&[1;32]);assert_eq!(&bytes[44..76],&[2;32]);assert_eq!(&bytes[76..108],&[3;32]);assert_eq!(&bytes[108..140],&[4;32]);
 let raw=atto_dst::trace_codec::encode(&trace).unwrap();assert_eq!(&bytes[140..144],&(raw.len() as u32).to_le_bytes());assert_eq!(&bytes[144..],raw.as_slice());
 assert_eq!(trace_binding::decode_for(&bytes,&i).unwrap(),trace);
 let mut replay=Session::new(trace_binding::replay_for(&bytes,&i).unwrap(),1);
 assert_eq!(replay.choose("actor.delivery.v1",&[1,2]).unwrap(),selected);assert_eq!(replay.finish().unwrap(),trace);
}
#[test]
fn each_identity_field_rejects_independently(){
 let i=identity();let t=Session::new(Seeded::new(0),0).finish().unwrap();let bytes=trace_binding::encode(&i,&t).unwrap();
 for offset in [12,44,76,108]{let mut bad=bytes.clone();bad[offset]^=1;assert_eq!(trace_binding::decode_for(&bad,&i),Err(BindingError::IdentityMismatch));}
 let mut wrong=i;wrong.initial_state[31]^=1;
 assert!(matches!(trace_binding::replay_for(&bytes,&wrong),Err(BindingError::IdentityMismatch)));
}
#[test]
fn reject_malformed_lengths_header_version_and_payload(){
 let i=identity();let t=Session::new(Seeded::new(0),0).finish().unwrap();let bytes=trace_binding::encode(&i,&t).unwrap();
 for n in 0..bytes.len(){assert!(trace_binding::decode_for(&bytes[..n],&i).is_err());}
 let mut bad=bytes.clone();bad.push(0);assert_eq!(trace_binding::decode_for(&bad,&i),Err(BindingError::Size));
 let mut bad=bytes.clone();bad[0]^=1;assert_eq!(trace_binding::decode_for(&bad,&i),Err(BindingError::Header));
 let mut bad=bytes.clone();bad[8]=2;assert_eq!(trace_binding::decode_for(&bad,&i),Err(BindingError::Version));
 let mut bad=bytes.clone();bad[144]^=1;assert!(matches!(trace_binding::decode_for(&bad,&i),Err(BindingError::Codec(_))));
 assert_eq!(trace_binding::decode_for(&vec![0;MAX_BOUND_BYTES+1],&i),Err(BindingError::Size));
}
