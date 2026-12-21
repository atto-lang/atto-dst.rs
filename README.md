# Atto DST

Rust library for deterministic simulation testing of Atto applications and runtimes.

## Execution layers

- **Cooperative local simulation:** seedable SplitMix64 decisions, virtual-time timer queue, bounded decision traces, strict replay. Only explicitly modeled events are controlled.
- **Antithesis:** optional Rust SDK integration for structured decisions, lifecycle and assertion macros inside a hosted simulation. Launch whole-system runs via the documented tenant API or CI integration after configuring containers and credentials separately. The SDK is not the hypervisor; no hosted run is launched by this library.
- **Atto hypervisor:** future independent VM execution backend. The reserved entry point returns BackendUnavailable; never silently fall back to local simulation.

## Example

```rust
use atto_dst::{Replay, Seeded, Session, TimerQueue};

let mut session = Session::new(Seeded::new(42), 10);
let mut timers = TimerQueue::default();
timers.schedule_after(5, "actor A").unwrap();
timers.schedule_after(5, "actor B").unwrap();
let first = timers.pop_next(&mut session).unwrap();
let second = timers.pop_next(&mut session).unwrap();
let trace = session.finish().unwrap();

let mut replay = Session::new(Replay::new(trace).unwrap(), 10);
let mut timers = TimerQueue::default();
timers.schedule_after(5, "actor A").unwrap();
timers.schedule_after(5, "actor B").unwrap();
assert_eq!(timers.pop_next(&mut replay).unwrap(), first);
assert_eq!(timers.pop_next(&mut replay).unwrap(), second);
replay.finish().unwrap();
```

Stable decision sites and strictly increasing stable IDs are required. Replay validates the full eligible ID set and selected ID; missing, extra, malformed or changed decisions are errors. Models must stop on errors and finish successful runs. Versioned traces can be persisted using `trace_codec::encode` and `trace_codec::decode`; see [the bounded wire format](docs/trace-format.md). Identical decisions do not prove identical state if the model reads uncontrolled entropy, I/O or wall time.

## Antithesis

Enable the `antithesis` Cargo feature. Call `atto_dst::antithesis::initialize()` at process startup and `setup_complete(&Default::default())` only once the system and workload are actually ready. Use `Session::new(atto_dst::antithesis::Antithesis, limit)` for choices. Call the re-exported assertion macros at stable assertion sites. Outside the hosted platform, SDK randomness may be nondeterministic; recorded local decisions can still be replayed.

References: [Rust SDK](https://antithesis.com/docs/reference/sdk/rust/), [launch API](https://antithesis.com/docs/reference/rest_api/), [environment](https://antithesis.com/docs/configuration/the_antithesis_environment/). No credentials or third-party uploads are required for local tests.

## Tests

```sh
cargo test --no-default-features
cargo test --all-features
```

See [architecture and roadmap](docs/architecture.md).
