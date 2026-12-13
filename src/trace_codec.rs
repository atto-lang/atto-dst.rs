//! Canonical, bounded binary interchange for cooperative decision traces.
//! Not an authenticated artifact, workload identifier or VM instruction trace.
use crate::{Decision, Trace, MAX_OPTIONS, TRACE_VERSION};

const MAGIC: &[u8; 8] = b"ATTODST\0";
pub const MAX_TRACE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_TRACE_DECISIONS: usize = 65_536;
pub const MAX_SITE_BYTES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecError {
    SizeLimit,
    InvalidHeader,
    UnsupportedVersion,
    Truncated,
    InvalidDecision,
    TrailingBytes,
}

impl std::fmt::Display for CodecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for CodecError {}

fn validate(d: &Decision) -> Result<(), CodecError> {
    if d.site.is_empty()
        || d.site.len() > MAX_SITE_BYTES
        || d.options.is_empty()
        || d.options.len() > MAX_OPTIONS
        || d.options.windows(2).any(|p| p[0] >= p[1])
        || d.options.binary_search(&d.selected).is_err()
    {
        return Err(CodecError::InvalidDecision);
    }
    Ok(())
}

/// Layout: magic, little-endian u32 version/count, then per decision:
/// u32 site byte length, UTF-8 site, u32 option count, u64 IDs, u64 selection.
pub fn encode(trace: &Trace) -> Result<Vec<u8>, CodecError> {
    if trace.version != TRACE_VERSION {
        return Err(CodecError::UnsupportedVersion);
    }
    if trace.decisions.len() > MAX_TRACE_DECISIONS {
        return Err(CodecError::SizeLimit);
    }
    let mut size = 16usize;
    for d in &trace.decisions {
        validate(d)?;
        size = size.checked_add(16 + d.site.len() + 8 * d.options.len())
            .ok_or(CodecError::SizeLimit)?;
        if size > MAX_TRACE_BYTES {
            return Err(CodecError::SizeLimit);
        }
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&trace.version.to_le_bytes());
    out.extend_from_slice(&(trace.decisions.len() as u32).to_le_bytes());
    for d in &trace.decisions {
        out.extend_from_slice(&(d.site.len() as u32).to_le_bytes());
        out.extend_from_slice(d.site.as_bytes());
        out.extend_from_slice(&(d.options.len() as u32).to_le_bytes());
        for id in &d.options {
            out.extend_from_slice(&id.to_le_bytes());
        }
        out.extend_from_slice(&d.selected.to_le_bytes());
    }
    Ok(out)
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], CodecError> {
        if n > self.0.len() {
            return Err(CodecError::Truncated);
        }
        let (prefix, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(prefix)
    }
    fn u32(&mut self) -> Result<u32, CodecError> {
        let mut bytes = [0; 4];
        bytes.copy_from_slice(self.take(4)?);
        Ok(u32::from_le_bytes(bytes))
    }
    fn u64(&mut self) -> Result<u64, CodecError> {
        let mut bytes = [0; 8];
        bytes.copy_from_slice(self.take(8)?);
        Ok(u64::from_le_bytes(bytes))
    }
}

/// Reject oversized, malformed, noncanonical and trailing input.
pub fn decode(bytes: &[u8]) -> Result<Trace, CodecError> {
    if bytes.len() > MAX_TRACE_BYTES {
        return Err(CodecError::SizeLimit);
    }
    let mut r = Reader(bytes);
    if r.take(8)? != MAGIC {
        return Err(CodecError::InvalidHeader);
    }
    let version = r.u32()?;
    if version != TRACE_VERSION {
        return Err(CodecError::UnsupportedVersion);
    }
    let count = r.u32()? as usize;
    if count > MAX_TRACE_DECISIONS {
        return Err(CodecError::SizeLimit);
    }
    // Each valid record requires at least 25 bytes.
    if count > r.0.len() / 25 {
        return Err(CodecError::Truncated);
    }
    let mut decisions = Vec::with_capacity(count);
    for _ in 0..count {
        let len = r.u32()? as usize;
        if len == 0 || len > MAX_SITE_BYTES {
            return Err(CodecError::InvalidDecision);
        }
        let site = std::str::from_utf8(r.take(len)?)
            .map_err(|_| CodecError::InvalidDecision)?;
        let n = r.u32()? as usize;
        if n == 0 || n > MAX_OPTIONS {
            return Err(CodecError::InvalidDecision);
        }
        if r.0.len() < 8 * (n + 1) {
            return Err(CodecError::Truncated);
        }
        let mut options = Vec::with_capacity(n);
        for _ in 0..n {
            options.push(r.u64()?);
        }
        let selected = r.u64()?;
        let d = Decision { site: site.to_owned(), options, selected };
        validate(&d)?;
        decisions.push(d);
    }
    if !r.0.is_empty() {
        return Err(CodecError::TrailingBytes);
    }
    Ok(Trace { version, decisions })
}
