# Architecture and roadmap

## Contract

A simulation is a model plus a decision source plus a bounded trace. Model inputs, build identity, initial state and event IDs must be held constant for replay. A timer queue selects only from events at the earliest virtual time. Stable IDs distinguish equal-time events. The queue commits delivery only after a valid choice. Decision limits bound exploration steps, not arbitrary model execution time or total memory.

Safety properties for the queue: time never decreases; each scheduled ID is delivered at most once; invalid decisions do not mutate the queue; replay rejects changed choice sites or option sets. The test suite samples 256 seeds and checks these properties on a small fixture; this is not a formal proof or a test of the real actor runtime.

## Milestones

1. Durable canonical trace format, workload/configuration hashes, resource bounds and replay of failing runs.
2. Atto runtime hooks: runnable actors, mailbox delivery, explicit suspension, virtual clocks, random choices, synthetic storage and network failures in isolated test models. Share the trace schema and fixtures across compiler backends; compare model state and outcomes, not backend-specific addresses or thread IDs.
3. Bounded exhaustive exploration, schedule minimization and formal state-machine verification of timer and mailbox invariants. Distinguish bounded results from general proofs.
4. Antithesis container workload, coverage instrumentation, tenant launch/report integration and reproducibility acceptance tests. Run only with explicit tenant configuration and authorized test workloads.
5. Independent VM prototype: deterministic CPU execution, virtual timers, virtual devices, snapshot/restore, reproducible inputs and state digests. Start with a single virtual CPU and a minimal guest. Evaluate existing emulators versus a custom implementation; hardware virtualization alone does not guarantee determinism. Add SMP only after a deterministic memory/scheduling contract is validated.

The cooperative trace contract is not a VM instruction trace. A real hypervisor needs a separate execution/session API, isolation, device models, checkpoint format, and record/replay validation. No guest execution is implemented here.
