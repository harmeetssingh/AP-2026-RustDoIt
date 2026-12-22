# RustDoIt — AP 2026

Group repository for the Advanced Programming course project, A.Y. 2026/2027.

## Group

**RustDoIt**: @lucarchive, @TommasoCattelan, @Majheaale, @hs824393.

## Components implemented in this repository

| Component | Crate | Contributors |
|---|---|---|
| Chart | `chart/` | @lucarchive, @TommasoCattelan |
| Admiralty | `admiralty/` | @Majheaale |
| Ship (traded) | `ship/` (package `rustdoit-ship`) | @all |
| Islands | `islands/<member>-<island>/` | each member, 2 Islands each |
| Cartographer | `cartographer/` | @hs824393 |
| Harness | `harness/` | @lucarchive |
    
## Build and run

```sh
cargo build --workspace
cargo run -p rustdoit-harness
```

## Using our Ship

Add this line to the `[dependencies]` of your harness, pinned to the commit you bought:

```toml
rustdoit-ship = { git = "https://github.com/lucarchive/AP-2026-RustDoIt", rev = "<commit>" }
```

## Customer support

Open an issue with the **Ship Support (RustDoIt)** template
(labels `bug` and `ship`).