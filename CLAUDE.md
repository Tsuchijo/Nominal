# Nominal

## Tests

Tests should only protect against major bugs: a crash, a ship, module, scenario or shader
that does not load, two computers in a shared game that no longer agree, or a crew that
gets stuck and cannot go on.

- Keep the set in `tests/core` small. A new feature does not need a test.
- Never test how a feature behaves in detail, balance numbers, looks or messages. Check
  those by playing, on the gun range, or with an offscreen render, and then throw the
  check away.
- If a change breaks a test that does not guard against a major bug, delete the test.
- Run them all with `cargo test --release --locked -- --include-ignored`.
