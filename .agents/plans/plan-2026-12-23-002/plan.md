# Plan: Huss and PU at the README path (#52, #51)

Scope: only Majheaale's islands. The other members' islands are not touched.

1. Split `islands/gill-islands/` into two crates, as #51 asks:
   - `islands/Majheaale-huss/`, package `rustdoit-majheaale-huss`;
   - `islands/Majheaale-pu/`, package `rustdoit-majheaale-pu`.

   The folder keeps the capital M, so the existing CODEOWNERS rule
   `/islands/Majheaale-*/` covers it (CODEOWNERS is case-sensitive).
2. Move the files with `git mv`. Each island module becomes the `lib.rs` of its crate.
   No change to the rules of the islands.
3. Change the imports of the tests.
4. Update the users of the old crate, only on the lines that name it:
   `chart/Cargo.toml`, `chart/src/group_roster.rs`, `ship/Cargo.toml`,
   `ship/tests/real_islands.rs`, `Cargo.lock`.
5. Check: fmt, clippy pedantic, all the tests of the workspace, same number of tests as before.
