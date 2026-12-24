# bok agent guide

`bok` is a Rust workspace with two crates: `crates/bok` (`no_std` facade) and `crates/macros` (`bok-macros` proc-macro crate).

## Rules

- Run cargo and tools through `mise`, never directly.
- Never compile Rust on macOS laptops; verify in CI or on an ephemeral Linux build host.
- Keep `crates/bok` `no_std` and dependency-free beyond `bok-macros`.
- Keep `bok-macros` on `syn 3`, `quote`, and `proc-macro2` with no `syn 2` crates.
- Keep every macro family behind its own additive feature (`builder`, `with`, `getters`, `enum-str`).
- Default generated builders to `Debug`, `#[must_use]`, and doc comments so strict lints pass without boilerplate.
- Never generate `bool` parameters by default; generate zero-arg flag toggles unless the caller opts in with `#[bok(bool_param)]`.
- Keep every default overridable through `#[bok(...)]`.
- Use `#[rstest]` and `insta` snapshots for expansion and behavior tests, plus compile-fail tests for typestate errors.
- Follow the [architecture decisions](openspec/decisions/2026-12-23-bok-architecture.md) for macro design and rollout order.
