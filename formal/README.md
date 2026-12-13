# Timer transition induction obligations

Run `z3 formal/timer-induction.smt2` from the repository root. Expected sequence:
```
sat
unsat
unsat
unsat
unsat
unsat
unsat
sat
unsat
unsat
```

The first SAT is a non-vacuity control. The second SAT witnesses a deliberately weakened minimum-time condition. Eight UNSAT checks rule out counterexamples to the stated abstract delivery and insertion obligations. The witness ID is arbitrary; this is not bounded to four timers. Empty initialization satisfies disjointness and the time floor vacuously. The abstract delivery selects a pending ID at the minimum timestamp, removes exactly that ID, and advances time to its timestamp. Fresh insertion requires a never-used ID and a timestamp no earlier than current time. The invalid-decision transition must leave the queue unchanged; this is checked by executable Rust tests, not this SMT file.

Mapping: TimerQueue::schedule_at checks time and next-ID overflow before insertion; pop_next builds eligible IDs from the earliest timestamp and checks the selected member before removing it and advancing time. The model assumes checked arithmetic and the freshness condition; it does not mechanically refine Rust BTreeMap operations, prove allocator behavior, verify fairness, or model native actor threads. At-most-once is not exactly-once liveness. Production compiler parity remains unverified. Local solver qualification was performed against the exact SMT blob using libz3; this is not a claim of a new successful GitHub Actions run.
