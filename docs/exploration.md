# Bounded schedule exploration

Use `explore::explore(max_runs, max_depth, run, visit)`. Each run builds a fresh model. The driver replays the next lexicographic prefix of the prior trace and selects the first ID after that prefix. A visitor receives each complete trace and its outcome; traces can be saved for replay. Application assertions may be returned as outcome data, whereas decision errors abort exploration with a partial trace. The driver reports `complete: false` on run-budget exhaustion; prefix divergence, missing decisions and depth exhaustion are errors. Limits are 10,000 runs and 64 decisions per run; these are not wall-clock or total allocation guarantees. Only a deterministic model with stable choice sites/eligible sets is eligible for completeness. No actual actor scheduler or hypervisor control is implied.

A prefix-provider divergence is latched; swallowing the error cannot turn a run into a successful completed prefix. A new exploration is required after divergence.
