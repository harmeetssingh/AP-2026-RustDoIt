# Plan: verify all Cartographer commands

Scope: `cartographer` crate.

## Rules

- Test every user command without altering unrelated observer or Admiralty logic.
- KISS: fix only defects discovered while checking the commands.

## Steps

1. Check all Cartographer user commands and controls.
2. Fix any command behavior that does not match the expected output.
3. Validate with `cargo test -p cartographer --lib` and write `result.md`.