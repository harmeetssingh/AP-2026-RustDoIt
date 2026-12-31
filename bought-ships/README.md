# Bought ships

The six Ships we bought from other groups at the fair. The crate wraps the ones that work, and
`bought_ships()` returns them ready to hand to the Admiralty.

| Ship | Repo | Commit | Works |
|---|---|---|---|
| In Rust We Trust | [in-rust-we-t-rust/AP-2026-Project](https://github.com/in-rust-we-t-rust/AP-2026-Project) | `d99b01f` | yes |
| Rustein Island | [GioBigno/rustein-island](https://github.com/GioBigno/rustein-island) | `5d9647b` | yes |
| Whole Lotta Panic | [AleRoncato/AP-2026-Whole-Lotta-Panic](https://github.com/AleRoncato/AP-2026-Whole-Lotta-Panic) | - | no, doesn't compile with our Common Code |
| Crabs Harbour | [CrabRavers/AP-2026-Project](https://github.com/CrabRavers/AP-2026-Project) | - | no, no ship in their repo yet |
| Unwrap() and Pray | - | - | no, no public repo |
| Unsafe | - | - | no, no public repo |

The four that don't work are not in `Cargo.toml` yet.

## Versions

- Each working Ship is pinned to a commit with `rev` in `Cargo.toml`, so a push to its repo can't
  change our build.
- These Ships use another version of the Common Code. The `[patch]` section in the root
  `Cargo.toml` makes them use our version (`ab2cbfa`), so everyone shares the same types.

## Tests

```sh
cargo test -p bought-ships
```

The test plays whole games in both modes, simultaneous and sequential, on our Chart with our
Islands. Our own Ship fills the empty slots. Each game must end, and its replay must match.
