# ADST portable decision trace v1

Canonical bytes, no padding, little endian. Header: ASCII ADST, u32 version=1, u32 decision count. Per decision: u32 UTF-8 site byte length, site bytes, u32 option count, that many strictly ascending u64 stable IDs, u64 selected ID (must be a member). Reject invalid UTF-8, empty sites/options, trailing bytes, unknown versions, invalid IDs, truncation. Maximum total bytes 16 MiB, count 65536, site 1024 bytes, options 65536. This does not capture workload identity, state digests or VM state; a separate run manifest must bind those before traces become runtime conformance evidence.

Golden fixture: site x, eligible IDs 2 and 7, selected 7:
```
414453540100000001000000010000007802000000020000000000000007000000000000000700000000000000
```

Qualification: enumerate all 81 assignments of four events to three integer timestamps and all 24 ID permutations (1944 schedules); accept exactly nondecreasing-time schedules, reject others, and round-trip/replay each accepted trace. This is a bounded executable model comparison, not an unbounded proof. Cross-backend adapters must use stable logical event IDs and explicit virtual clocks rather than OS thread IDs or wall time.
