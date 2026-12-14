# Payload ownership regression

The serial integrated actor harness is exercised with non-Copy, non-Clone payloads that increment per-object counters on Rust Drop. Full and stale-generation rejection preserve caller ownership, cancellation/panic retirement transfers queued ownership, delivery transfers one payload, and dropping the harness cleans up remaining queued payloads. Every object is destroyed exactly once in this fixture. This is not a concurrent runtime reclamation or physical-exit proof.
