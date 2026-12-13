//! Canonical decision trace interchange. This is not a VM snapshot format.
use crate::{Decision, Trace, MAX_OPTIONS, TRACE_VERSION};

pub const MAX_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_DECISIONS: usize = 65_536;
pub const MAX_SITE_BYTES: usize = 1024;
const MAGIC: &[u8; 4] = b"ADST";

#[derive(Debug, PartialEq, Eq)]
pub enum WireError {
    Limit, Truncated, Magic, Version, InvalidDecision, Utf8, Trailing,
}

fn validate(d: &Decision) -> Result<(), WireError> {
    if d.site.is_empty() || d.site.len() > MAX_SITE_BYTES ||
       d.options.is_empty() || d.options.len() > MAX_OPTIONS {
        return Err(WireError::Limit);
    }
    if d.options.windows(2).any(|w| w[0] >= w[1]) ||
        d.options.binary_search(&d.selected).is_err() {
        return Err(WireError::InvalidDecision);
    }
    Ok(())
}

pub fn encode(trace: &Trace) -> Result<Vec<u8>, WireError> {
    if trace.version != TRACE_VERSION { return Err(WireError::Version); }
    if trace.decisions.len() > MAX_DECISIONS { return Err(WireError::Limit); }
    let mut size = 12usize;
    for d in &trace.decisions {
        validate(d)?;
        size = size.checked_add(16 + d.site.len() + 8 * d.options.len())
            .ok_or(WireError::Limit)?;
        if size > MAX_BYTES { return Err(WireError::Limit); }
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&trace.version.to_le_bytes());
    out.extend_from_slice(&(trace.decisions.len() as u32).to_le_bytes());
    for d in &trace.decisions {
        out.extend_from_slice(&(d.site.len() as u32).to_le_bytes());
        out.extend_from_slice(d.site.as_bytes());
        out.extend_from_slice(&(d.options.len() as u32).to_le_bytes());
        for id in &d.options { out.extend_from_slice(&id.to_le_bytes()); }
        out.extend_from_slice(&d.selected.to_le_bytes());
    }
    Ok(out)
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], WireError> {
        if n > self.0.len() { return Err(WireError::Truncated); }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }
    fn u32(&mut self) -> Result<u32, WireError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().map_err(|_| WireError::Truncated)?))
    }
    fn u64(&mut self) -> Result<u64, WireError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().map_err(|_| WireError::Truncated)?))
    }
}

pub fn decode(input: &[u8]) -> Result<Trace, WireError> {
    if input.len() > MAX_BYTES { return Err(WireError::Limit); }
    let mut r = Reader(input);
    if r.take(4)? != MAGIC { return Err(WireError::Magic); }
    let version = r.u32()?;
    if version != TRACE_VERSION { return Err(WireError::Version); }
    let count = r.u32()? as usize;
    if count > MAX_DECISIONS { return Err(WireError::Limit); }
    // Smallest record is 25 bytes; reject impossible counts before allocation.
    if count > r.0.len() / 25 { return Err(WireError::Truncated); }
    let mut decisions = Vec::with_capacity(count);
    for _ in 0..count {
        let len = r.u32()? as usize;
        if len == 0 || len > MAX_SITE_BYTES { return Err(WireError::Limit); }
        let site = std::str::from_utf8(r.take(len)?).map_err(|_| WireError::Utf8)?.to_owned();
        let n = r.u32()? as usize;
        if n == 0 || n > MAX_OPTIONS { return Err(WireError::Limit); }
        if n + 1 > r.0.len() / 8 { return Err(WireError::Truncated); }
        let mut options = Vec::with_capacity(n);
        for _ in 0..n { options.push(r.u64()?); }
        let d = Decision { site, options, selected: r.u64()? };
        validate(&d)?;
        decisions.push(d);
    }
    if !r.0.is_empty() { return Err(WireError::Trailing); }
    Ok(Trace { version, decisions })
}
