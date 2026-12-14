# Cooperative replay wire format v1

This binary format stores choices, not arbitrary model state. All integers are unsigned little-endian. The canonical layout is eight magic bytes (ASCII ATTODST followed by NUL), u32 version (1), u32 record count, then for every record: u32 UTF-8 site byte length, site bytes, u32 option count, sorted unique u64 stable option IDs, u64 selected ID. No trailing bytes. The selection must belong to the option set. Sites are nonempty, at most 1024 bytes. At most 65536 records, 65536 options per record and 8 MiB encoded bytes. Invalid or truncated data fails explicitly.

Use trace_codec::encode and trace_codec::decode to save and load a trace, then use Replay::new and Session::finish to check the complete run. The golden bytes in tests/trace_codec.rs are a candidate cross-backend fixture. Persist the original workload and build/configuration identity separately; the wire format is not authenticated and does not guarantee equivalent model state. A Session enforces the interchange site, record and byte limits before invoking its decision provider; manually constructed Trace values are independently validated by the codec.

Future work: versioned workload identity envelope, actual actor runtime hooks, bounded exhaustive exploration and independent VM replay. No hosted test run or hypervisor is implemented by this format.

Replay provider divergence or exhaustion is terminal for that provider instance: subsequent choices and finish report the first error even if the caller ignored it. Session preflight budget and option validation errors remain separate and may be retried without calling the provider.
