# Mailbox implementation comparison

Enumerates all 46,656 length-six sequences of six operations (send, close, delivery for each of two actors). Each prefix starts with a fresh Rust mailbox and independent reference list, checks admission, returned payload, selected delivery, rejection atomicity and pending count, then drains and compares remaining messages. Shorter operation prefixes are checked within those sequences. This is a bounded executable implementation comparison, not a full refinement proof or a test of concurrent production actors.
