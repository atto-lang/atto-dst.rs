# Integrated actor reference comparison

Enumerate all 59,049 length-five sequences of nine operation choices: send, cancel, restart for either actor, delivery selecting the lowest or highest eligible DATA head, and zero-budget delivery. An independent global reference list checks every prefix for generation fencing, CONTROL priority, FIFO, retired message conservation and failure atomicity. Two actors, capacity two per actor and three aggregate. This is an executable comparison of the serial Rust harness, not a proof of real thread scheduling or unbounded refinement.
