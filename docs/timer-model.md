# Bounded timer model qualification

Enumerate all 81 assignments of four events to three integer timestamps and all 24 ID permutations (1944 schedules); accept exactly nondecreasing-time schedules, reject others, and round-trip/replay each accepted trace through the canonical trace_codec. This is bounded executable model comparison, not an unbounded proof. Stable event IDs and virtual clocks are the portable contract. See trace-format.md for the sole v1 wire format.
