# Plan: review of the test bench (C3) against spec v1.5 and the protocol

1. Compare `tests/banco/mod.rs` and `tests/banco_prova.rs` with spec v1.5 §5.11, the
   protocol (Rounds, Rejections, Islands) and AGENTS.md.
2. Rename to the English names of v1.5 (Appendix C): `tests/bench/mod.rs`, `TestSea`,
   `TestIsland`, `MatchResult`, `simple`, `generate`, `play`, and the fields of §5.11.
3. Fix the rule mismatches found in step 1.
4. Add `TestSea::with_real_islands` (§5.11, "Isole vere sul banco").
5. Translate comments to English (as the rest of the repo) and comment the non-obvious rules.
6. Add tests for every fix; run fmt, clippy pedantic and the workspace tests on `main`.
