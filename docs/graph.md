# Cooperative graph checkpoints

Call GraphCut::capture after a completed turn with an independently supplied ordered list of live actor keys and expected inbox cursors. Supply every graph owner exactly once. The model must account for external work and ensure cursors agree with delivery history. Scalar state and pending events are captured in the same cut. Restore allocates separate storage for every branch.

AG01 stores a four-byte magic, u64 slot, generation and cursor, u32 root and node count, then each i64 value, u32 degree and ordered u32 destination indices. All integers are little endian. Indices are local to a single graph. Repeated edges and cycles are legal. Unreachable nodes are rejected. Limits are 4096 nodes and 16384 edges per graph and 4 MiB of encoded graphs per cut.

Structural validation cannot detect all changes to values or establish provenance. Use trusted images. This model excludes native addresses, general guest layouts, shared guest memory and suspended frames.

Run `cargo test --test graph`.
