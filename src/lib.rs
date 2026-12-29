#![forbid(unsafe_code)]
//! Cooperative simulation primitives. No host scheduling or I/O is virtualized.

pub mod explore;
pub mod observe;
pub mod minimize;
pub mod mailbox;
pub mod lifecycle;
pub mod actors;
pub mod checkpoint;
pub mod graph;
pub use actors::Actors;

use std::collections::BTreeMap;
use std::fmt;

pub const TRACE_VERSION: u32 = 1;
pub const MAX_OPTIONS: usize = 65_536;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    EmptyOptions,
    TooManyOptions,
    NonCanonicalOptions,
    DecisionLimit,
    InvalidSite,
    TraceSizeLimit,
    InvalidChoice,
    UnsupportedTraceVersion,
    ReplayExhausted,
    ReplayDiverged { index: usize },
    ReplayTrailing { remaining: usize },
    TimeReversal,
    Overflow,
    BackendUnavailable,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

impl std::error::Error for Error {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub site: String,
    pub options: Vec<u64>,
    pub selected: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trace {
    pub version: u32,
    pub decisions: Vec<Decision>,
}

/// A provider chooses one of the stable IDs supplied by the model.
pub trait DecisionSource {
    fn choose(&mut self, site: &str, options: &[u64]) -> Result<u64, Error>;

    fn finish(&self) -> Result<(), Error> {
        Ok(())
    }
}

/// SplitMix64 with explicit wrapping arithmetic; not a cryptographic RNG.
pub struct Seeded {
    state: u64,
}

impl Seeded {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
}

impl DecisionSource for Seeded {
    fn choose(&mut self, _: &str, options: &[u64]) -> Result<u64, Error> {
        if options.is_empty() {
            return Err(Error::EmptyOptions);
        }
        let n = options.len() as u64;
        let threshold = n.wrapping_neg() % n;
        loop {
            let value = self.next();
            if value >= threshold {
                return Ok(options[(value % n) as usize]);
            }
        }
    }
}

pub struct Replay {
    trace: Trace,
    cursor: usize,
    failure: Option<Error>,
}

impl Replay {
    pub fn new(trace: Trace) -> Result<Self, Error> {
        if trace.version != TRACE_VERSION {
            return Err(Error::UnsupportedTraceVersion);
        }
        Ok(Self { trace, cursor: 0, failure: None })
    }
}

impl DecisionSource for Replay {
    fn choose(&mut self, site: &str, options: &[u64]) -> Result<u64, Error> {
        if let Some(error) = &self.failure { return Err(error.clone()); }
        let result = match self.trace.decisions.get(self.cursor) {
            None => Err(Error::ReplayExhausted),
            Some(record) if record.site != site || record.options != options
                || !options.contains(&record.selected) =>
                Err(Error::ReplayDiverged { index: self.cursor }),
            Some(record) => Ok(record.selected),
        };
        match result {
            Ok(selected) => { self.cursor += 1; Ok(selected) }
            Err(error) => { self.failure = Some(error.clone()); Err(error) }
        }
    }

    fn finish(&self) -> Result<(), Error> {
        if let Some(error) = &self.failure { return Err(error.clone()); }
        let remaining = self.trace.decisions.len() - self.cursor;
        if remaining == 0 {
            Ok(())
        } else {
            Err(Error::ReplayTrailing { remaining })
        }
    }
}

/// A bounded record/replay session. Options must be strictly increasing IDs.
/// Models must stop on any error and call finish even on successful termination.
pub struct Session<S> {
    source: S,
    limit: usize,
    encoded_bytes: usize,
    trace: Trace,
}

impl<S: DecisionSource> Session<S> {
    pub fn new(source: S, limit: usize) -> Self {
        Self {
            source,
            limit,
            encoded_bytes: 16,
            trace: Trace { version: TRACE_VERSION, decisions: Vec::new() },
        }
    }

    pub fn choose(&mut self, site: &str, options: &[u64]) -> Result<u64, Error> {
        if self.trace.decisions.len() >= self.limit
            || self.trace.decisions.len() >= trace_codec::MAX_TRACE_DECISIONS
        {
            return Err(Error::DecisionLimit);
        }
        if options.is_empty() {
            return Err(Error::EmptyOptions);
        }
        if options.len() > MAX_OPTIONS {
            return Err(Error::TooManyOptions);
        }
        if options.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(Error::NonCanonicalOptions);
        }
        if site.is_empty() || site.len() > trace_codec::MAX_SITE_BYTES {
            return Err(Error::InvalidSite);
        }
        // Header and record lengths match trace_codec's canonical v1 layout.
        let next_bytes = self.encoded_bytes
            .checked_add(16 + site.len() + 8 * options.len())
            .filter(|&n| n <= trace_codec::MAX_TRACE_BYTES)
            .ok_or(Error::TraceSizeLimit)?;
        let selected = self.source.choose(site, options)?;
        if options.binary_search(&selected).is_err() {
            return Err(Error::InvalidChoice);
        }
        self.trace.decisions.push(Decision {
            site: site.to_owned(),
            options: options.to_vec(),
            selected,
        });
        self.encoded_bytes = next_bytes;
        Ok(selected)
    }

    /// Inspect the partial trace after a model failure.
    pub fn trace(&self) -> &Trace {
        &self.trace
    }

    pub fn finish(self) -> Result<Trace, Error> {
        self.source.finish()?;
        Ok(self.trace)
    }
}

/// Discrete virtual-time queue. Equal-time events are selected by the provider.
/// No wall clock, sleeps, threads, or host randomness are used here.
pub struct TimerQueue<T> {
    now: u64,
    next_id: u64,
    pending: BTreeMap<(u64, u64), T>,
}

impl<T> Default for TimerQueue<T> {
    fn default() -> Self {
        Self { now: 0, next_id: 0, pending: BTreeMap::new() }
    }
}

impl<T> TimerQueue<T> {
    pub fn now(&self) -> u64 {
        self.now
    }

    pub fn schedule_at(&mut self, at: u64, payload: T) -> Result<u64, Error> {
        if at < self.now {
            return Err(Error::TimeReversal);
        }
        let id = self.next_id;
        self.next_id = id.checked_add(1).ok_or(Error::Overflow)?;
        self.pending.insert((at, id), payload);
        Ok(id)
    }

    pub fn schedule_after(&mut self, delay: u64, payload: T) -> Result<u64, Error> {
        let at = self.now.checked_add(delay).ok_or(Error::Overflow)?;
        self.schedule_at(at, payload)
    }

    pub fn pop_next<S: DecisionSource>(
        &mut self,
        session: &mut Session<S>,
    ) -> Result<Option<(u64, T)>, Error> {
        let Some((&(at, _), _)) = self.pending.first_key_value() else {
            return Ok(None);
        };
        let options: Vec<_> = self.pending.range((at, 0)..=(at, u64::MAX))
            .take(MAX_OPTIONS + 1)
            .map(|(&( _, id), _)| id)
            .collect();
        let selected = session.choose("timer.delivery.v1", &options)?;
        let payload = self.pending.remove(&(at, selected)).ok_or(Error::InvalidChoice)?;
        self.now = at;
        Ok(Some((selected, payload)))
    }
}

/// Reserved VM boundary: unsupported execution must fail, never silently
/// fall back to a cooperative simulator.
pub struct AttoHypervisor;

impl AttoHypervisor {
    pub fn start() -> Result<(), Error> {
        Err(Error::BackendUnavailable)
    }
}

#[cfg(feature = "antithesis")]
pub mod antithesis {
    use super::{DecisionSource, Error};

    /// Initialize the SDK once at process startup, before other SDK calls.
    pub use antithesis_sdk::antithesis_init as initialize;
    pub use antithesis_sdk::lifecycle::setup_complete;
    pub use antithesis_sdk::{assert_always, assert_sometimes};

    /// Uses SDK-controlled choices at the decision point, not as a PRNG seed.
    /// Outside the hosted environment the SDK may use local randomness.
    pub struct Antithesis;

    impl DecisionSource for Antithesis {
        fn choose(&mut self, _: &str, options: &[u64]) -> Result<u64, Error> {
            antithesis_sdk::random::random_choice(options)
                .copied()
                .ok_or(Error::EmptyOptions)
        }
    }
}

/// Bounded portable decision trace interchange.
pub mod trace_codec;
pub mod trace_binding;
