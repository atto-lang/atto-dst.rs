//! Candidate v1 envelope for binding a decision trace to a caller-verified workload.
//! Digests are supplied by the caller; this module neither computes nor authenticates them.
use crate::{trace_codec::{self, CodecError, MAX_TRACE_BYTES}, Trace, Replay};

const MAGIC: &[u8;8] = b"ATTOBND\0";
const VERSION:u32 = 1;
const HEADER:usize = 8+4+4*32+4;
pub const MAX_BOUND_BYTES:usize = HEADER+MAX_TRACE_BYTES;

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct Identity {
    pub workload: [u8;32],
    pub contract: [u8;32],
    pub initial_state: [u8;32],
    pub configuration: [u8;32],
}
#[derive(Debug,PartialEq,Eq)]
pub enum BindingError { Size, Header, Version, IdentityMismatch, Codec(CodecError) }

/// Encode exact identity bytes followed by the existing canonical trace codec.
/// No implicit backend executable identity: record it separately in a run receipt.
pub fn encode(identity:&Identity, trace:&Trace)->Result<Vec<u8>,BindingError> {
    let inner=trace_codec::encode(trace).map_err(BindingError::Codec)?;
    let mut bytes=Vec::with_capacity(HEADER+inner.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&VERSION.to_le_bytes());
    for digest in [&identity.workload,&identity.contract,&identity.initial_state,&identity.configuration] {
        bytes.extend_from_slice(digest);
    }
    bytes.extend_from_slice(&(inner.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&inner);
    Ok(bytes)
}

/// Check the caller's independently established identity before decoding the payload.
/// Reject trailing bytes, mismatched lengths and oversized records.
pub fn decode_for(bytes:&[u8], expected:&Identity)->Result<Trace,BindingError> {
    if bytes.len()>MAX_BOUND_BYTES || bytes.len()<HEADER {return Err(BindingError::Size);}
    if &bytes[..8]!=MAGIC {return Err(BindingError::Header);}
    let version=u32::from_le_bytes(bytes[8..12].try_into().expect("fixed header"));
    if version!=VERSION {return Err(BindingError::Version);}
    for (i,digest) in [&expected.workload,&expected.contract,&expected.initial_state,&expected.configuration].iter().enumerate() {
        let start=12+32*i;
        if &bytes[start..start+32]!=digest.as_slice() {return Err(BindingError::IdentityMismatch);}
    }
    let n=u32::from_le_bytes(bytes[HEADER-4..HEADER].try_into().expect("fixed header")) as usize;
    if n>MAX_TRACE_BYTES || n!=bytes.len()-HEADER {return Err(BindingError::Size);}
    trace_codec::decode(&bytes[HEADER..]).map_err(BindingError::Codec)
}

/// A replay session can only be constructed after identity and canonical trace validation.
pub fn replay_for(bytes:&[u8],expected:&Identity)->Result<Replay,BindingError>{
    let trace=decode_for(bytes,expected)?;
    Replay::new(trace).map_err(|_|BindingError::Codec(CodecError::UnsupportedVersion))
}
