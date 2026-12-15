
# Plan — Mesiano Island: code review, AI Q answers, tests
 
Task: review `islands/lucarchive-mesiano/src/lib.rs` (rewritten by lucarchive), answer the two `AI Q` comments,
write the tests the second `AI Q` asks for, and explain how to declare AI usage according to `AI-statement.pdf`.
 
Constraint: lucarchive's code is not modified. Tests are added in `mod tests`; fixes are only proposed.
 
1. Build the file as it is, in a scratch copy of the workspace, and run
   `cargo clippy --all-targets -- -W clippy::pedantic -D warnings` and `cargo fmt --check`, the same checks as the CI.
2. Review against the Main document (§4 Islands), the shared `Island` trait (Common Code).
3. Answer `AI Q: Are those stats too gimmicky?` with the numbers of the current policy
   (1 berth, 3 + 3 rounds, weakening of 2, 1 HP once).
4. Write easy-to-read tests in `mod tests`:
   - helpers: `within_three()`, `island_with(clue)`, `pass_rounds(island, n)`;
   - groups: mooring, clues, services; test names that read as sentences;
   - include the cases suspected to break: a Ship waiting longer than `WAIT_TIME` before asking
     (possible underflow in `rounds_left`) and `ask_history` after several moorings (`//TODO history` in `moor`);
   - put the AI declaration above the module (AI-statement §2.2).
5. Run the tests on the unmodified code and report which fail and why.
6. Check the proposed fixes on a separate copy only: tests, clippy and fmt must pass.
7. Explain the AI declaration: the general declaration in `main` (§2.1) and the prompt in the comment of every
   generated function (§2.2), applied to the functions of this file.
 
