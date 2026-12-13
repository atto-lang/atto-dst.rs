use atto_dst::{DecisionSource, Error, Session};
use atto_dst::trace_codec::{encode, MAX_SITE_BYTES, MAX_TRACE_BYTES, MAX_TRACE_DECISIONS};
use std::cell::Cell;

struct Count<'a>(&'a Cell<usize>);
impl DecisionSource for Count<'_> {
    fn choose(&mut self, _: &str, options: &[u64]) -> Result<u64, Error> {
        self.0.set(self.0.get() + 1);
        Ok(options[0])
    }
}

#[test]
fn site_validation_precedes_provider_invocation() {
    let calls = Cell::new(0);
    let mut s = Session::new(Count(&calls), 3);
    assert_eq!(s.choose("", &[1]), Err(Error::InvalidSite));
    assert_eq!(s.choose(&"é".repeat(MAX_SITE_BYTES / 2 + 1), &[1]), Err(Error::InvalidSite));
    assert_eq!(calls.get(), 0);
    assert_eq!(s.choose(&"é".repeat(MAX_SITE_BYTES / 2), &[1]), Ok(1));
    assert_eq!(calls.get(), 1);
    assert!(encode(&s.finish().unwrap()).is_ok());
}

#[test]
fn cumulative_budget_is_atomic_and_encodable() {
    let calls = Cell::new(0);
    let mut s = Session::new(Count(&calls), usize::MAX);
    let options: Vec<u64> = (0..65_536).collect();
    let record_bytes = 16 + 1 + options.len() * 8;
    let admitted = (MAX_TRACE_BYTES - 16) / record_bytes;
    for _ in 0..admitted {
        assert_eq!(s.choose("x", &options), Ok(0));
    }
    assert_eq!(s.choose("x", &options), Err(Error::TraceSizeLimit));
    assert_eq!(calls.get(), admitted);
    assert_eq!(s.trace().decisions.len(), admitted);
    assert_eq!(encode(s.trace()).unwrap().len(), 16 + admitted * record_bytes);
    assert_eq!(s.choose("small", &[7]), Ok(7));
    assert!(encode(&s.finish().unwrap()).is_ok());
}

#[test]
fn decision_count_cap_applies_even_with_unbounded_user_limit() {
    let calls = Cell::new(0);
    let mut s = Session::new(Count(&calls), usize::MAX);
    for _ in 0..MAX_TRACE_DECISIONS { s.choose("x", &[1]).unwrap(); }
    assert_eq!(s.choose("x", &[1]), Err(Error::DecisionLimit));
    assert_eq!(calls.get(), MAX_TRACE_DECISIONS);
    assert!(encode(&s.finish().unwrap()).is_ok());
}
