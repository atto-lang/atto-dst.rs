use atto_dst::trace_codec::{decode, encode, CodecError, MAX_SITE_BYTES, MAX_TRACE_BYTES, MAX_TRACE_DECISIONS};
use atto_dst::{Decision, Replay, Seeded, Session, TimerQueue, Trace, TRACE_VERSION};

fn fixture() -> Trace {
    Trace { version: TRACE_VERSION, decisions: vec![Decision {
        site: "x".into(), options: vec![7, 9], selected: 9,
    }] }
}

#[test]
fn canonical_wire_bytes() {
    let expected: &[u8] = &[
        65, 84, 84, 79, 68, 83, 84, 0, 1, 0, 0, 0, 1, 0, 0, 0,
        1, 0, 0, 0, 120, 2, 0, 0, 0,
        7, 0, 0, 0, 0, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0,
        9, 0, 0, 0, 0, 0, 0, 0,
    ];
    assert_eq!(encode(&fixture()).unwrap().as_slice(), expected);
    assert_eq!(decode(expected).unwrap(), fixture());
}

#[test]
fn replay_survives_serialization() {
    for seed in 0..64 {
        let mut q = TimerQueue::default();
        let mut s = Session::new(Seeded::new(seed), 3);
        for payload in [10, 20, 30] {
            q.schedule_at(5, payload).unwrap();
        }
        let first: Vec<_> = (0..3).map(|_| q.pop_next(&mut s).unwrap()).collect();
        let t = s.finish().unwrap();
        let wire = encode(&t).unwrap();
        let mut replay = Session::new(Replay::new(decode(&wire).unwrap()).unwrap(), 3);
        let mut q = TimerQueue::default();
        for payload in [10, 20, 30] {
            q.schedule_at(5, payload).unwrap();
        }
        let second: Vec<_> = (0..3).map(|_| q.pop_next(&mut replay).unwrap()).collect();
        assert_eq!(first, second);
        assert_eq!(encode(&replay.finish().unwrap()).unwrap(), wire);
    }
}

#[test]
fn reject_every_truncation_and_trailing_bytes() {
    let mut bytes = encode(&fixture()).unwrap();
    for i in 0..bytes.len() {
        assert!(decode(&bytes[..i]).is_err(), "accepted prefix {i}");
    }
    bytes.push(0);
    assert_eq!(decode(&bytes), Err(CodecError::TrailingBytes));
}

#[test]
fn reject_invalid_header_version_utf8_selection_and_counts() {
    let wire = encode(&fixture()).unwrap();
    for (offset, replacement, error) in [
        (0, 0, CodecError::InvalidHeader),
        (8, 2, CodecError::UnsupportedVersion),
        (20, 255, CodecError::InvalidDecision),
        (25, 9, CodecError::InvalidDecision),
        (41, 8, CodecError::InvalidDecision),
    ] {
        let mut bytes = wire.clone();
        bytes[offset] = replacement;
        assert_eq!(decode(&bytes), Err(error));
    }
    let mut bytes = wire.clone();
    bytes[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(decode(&bytes), Err(CodecError::SizeLimit));
    let mut bytes = wire;
    bytes[21..25].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(decode(&bytes), Err(CodecError::InvalidDecision));
}

#[test]
fn bounds_and_invalid_in_memory_records() {
    assert_eq!(decode(&vec![0; MAX_TRACE_BYTES + 1]), Err(CodecError::SizeLimit));
    let mut t = fixture();
    t.decisions[0].site = "a".repeat(MAX_SITE_BYTES + 1);
    assert_eq!(encode(&t), Err(CodecError::InvalidDecision));
    t = fixture();
    t.decisions[0].options = vec![9, 7];
    assert_eq!(encode(&t), Err(CodecError::InvalidDecision));
    t = fixture();
    t.decisions = vec![t.decisions[0].clone(); MAX_TRACE_DECISIONS + 1];
    assert_eq!(encode(&t), Err(CodecError::SizeLimit));
    t = fixture();
    t.decisions[0].options = (0..65_536).collect();
    t.decisions = vec![t.decisions[0].clone(); 17];
    assert_eq!(encode(&t), Err(CodecError::SizeLimit));
}

#[test]
fn empty_and_unicode_traces_roundtrip() {
    let mut t = Trace { version: TRACE_VERSION, decisions: vec![] };
    assert_eq!(decode(&encode(&t).unwrap()).unwrap(), t);
    t = fixture();
    t.decisions[0].site = "actor.é".into();
    assert_eq!(decode(&encode(&t).unwrap()).unwrap(), t);
}
