//! Bounded lexicographic exploration of cooperative decision trees.
//! A model must start from fresh, equivalent state on every invocation.
use crate::{Decision, DecisionSource, Error, Session, Trace};

pub const MAX_RUNS: usize = 10_000;
pub const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Summary {
    pub runs: usize,
    /// True only when every branch of the observed decision tree was exhausted.
    pub complete: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExploreError {
    InvalidBudget,
    Model { error: Error, partial: Trace },
    Prefix(Error),
}

/// Internally constructed source: replay the requested prefix, then take the
/// first eligible stable ID. Changed prefix sites/options fail closed.
pub struct PrefixSource {
    prefix: Vec<Decision>,
    cursor: usize,
    failure: Option<Error>,
}
impl DecisionSource for PrefixSource {
    fn choose(&mut self, site: &str, options: &[u64]) -> Result<u64, Error> {
        if let Some(error) = &self.failure { return Err(error.clone()); }
        if let Some(record) = self.prefix.get(self.cursor) {
            if record.site != site || record.options != options
                || options.binary_search(&record.selected).is_err()
            {
                let error = Error::ReplayDiverged { index: self.cursor };
                self.failure = Some(error.clone());
                return Err(error);
            }
            self.cursor += 1;
            Ok(record.selected)
        } else {
            options.first().copied().ok_or(Error::EmptyOptions)
        }
    }
    fn finish(&self) -> Result<(), Error> {
        if let Some(error) = &self.failure { return Err(error.clone()); }
        let remaining = self.prefix.len() - self.cursor;
        if remaining == 0 {
            Ok(())
        } else {
            Err(Error::ReplayTrailing { remaining })
        }
    }
}

fn next_prefix(trace: &Trace) -> Option<Vec<Decision>> {
    for (index, d) in trace.decisions.iter().enumerate().rev() {
        let pos = d.options.binary_search(&d.selected).ok()?;
        if let Some(&next) = d.options.get(pos + 1) {
            let mut prefix = trace.decisions[..=index].to_vec();
            prefix[index].selected = next;
            return Some(prefix);
        }
    }
    None
}

/// Run each discovered schedule once in lexicographic decision order.
/// A fresh model must be constructed inside each call to run. Model errors
/// return the partial trace; application assertions may instead be represented
/// in T and observed by visit. Visit is called only on fully consumed runs.
/// No claim of completeness for uncontrolled time, RNG, I/O, or threads.
pub fn explore<T>(
    max_runs: usize,
    max_depth: usize,
    mut run: impl FnMut(&mut Session<PrefixSource>) -> Result<T, Error>,
    mut visit: impl FnMut(&Trace, &T),
) -> Result<Summary, ExploreError> {
    if max_runs == 0 || max_runs > MAX_RUNS || max_depth > MAX_DEPTH {
        return Err(ExploreError::InvalidBudget);
    }
    let mut prefix = Vec::new();
    for runs in 1..=max_runs {
        let mut session = Session::new(PrefixSource { prefix, cursor: 0, failure: None }, max_depth);
        let result = match run(&mut session) {
            Ok(value) => value,
            Err(error) => return Err(ExploreError::Model {
                error, partial: session.trace().clone(),
            }),
        };
        let trace = session.finish().map_err(ExploreError::Prefix)?;
        visit(&trace, &result);
        match next_prefix(&trace) {
            Some(next) => prefix = next,
            None => return Ok(Summary { runs, complete: true }),
        }
    }
    Ok(Summary { runs: max_runs, complete: false })
}
