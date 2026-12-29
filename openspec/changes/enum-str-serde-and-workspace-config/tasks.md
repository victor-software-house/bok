# Tasks: `EnumStr` serde, `Copy` default, multi-aliases, and workspace config

## 1. Schema, codegen, and grammar

- [x] 1.1 Update [`grammar.toml`][grammar-toml], [`config.toml`][config-toml],
  [`bok.rs`][bok-schema-rs], and [`bok-codegen`][codegen-main] for `EnumStr`
  serde options, `aliases(...)`, and `FieldParser::RustPath`.
  - Verify: `mise run codegen:check` passes with updated generated modules and
    [`bok.schema.json`][bok-schema-json].
  - Evidence (2026-12-28 UTC): Ran `mise run codegen:check` on a Linux build host
    `bok-verify` (18/18 tests, clippy, and drift check green).

## 2. Macro implementation

- [x] 2.1 Flip `ReceiverMode::default()` to `Copy` in [`policies.rs`][policies-rs]
  and add `parse_non_empty_str_list` in [`parse.rs`][parse-rs].
  - Verify: `bok-macros` unit and snapshot tests compile and pass.
  - Evidence (2026-12-28 UTC): Ran `mise run test` on `bok-verify` (429/429
    `bok-macros` unit tests green with updated snapshots).
- [x] 2.2 Implement `EnumStr` `Serialize` / `Deserialize`, `serde_crate`,
  conflict checks, uninhabited enum safety, and `aliases(...)` in
  [`enum_str.rs`][enum-str-rs] and [`emit.rs`][emit-rs].
  - Verify: expansion and error snapshots cover all serde modes, conflicts,
    `no_copy`, and `aliases(...)`.
  - Evidence (2026-12-28 UTC): Inspected every new `.snap` and `.stderr` file;
    `mise run lint`, `check:features`, and `test` passed with zero warnings.
- [x] 2.3 Implement Cargo-faithful `[workspace.metadata.bok]` discovery,
  layered merging, cache stamping, and relative `dep_track` in
  [`config.rs`][config-rs], [`reader.rs`][reader-rs], and
  [`config/emit.rs`][config-emit-rs].
  - Verify: workspace cascade, override, exclusion, and cache tests pass.
  - Evidence (2026-12-28 UTC): Added disk fixtures and layered tests in
    [`config/tests.rs`][config-tests]; all passed under `mise run test`.

## 3. Tests, docs, and verification

- [x] 3.1 Add integration, `serde_json`, `no_std`, `no_implicit_prelude`,
  `trybuild`, and disk-fixture tests in [`crates/bok/tests/`][it-enum-str] and
  [`crates/macros/`][config-tests].
  - Verify: `mise run -c verify` passes on a Linux build host and in CI.
  - Evidence (2026-12-28 UTC): Ran full offline suite (`codegen:check`, `test`,
    `test:doc`, `lint`, `check:features`, `format`, `deny`, `deps`, `doc`,
    `check:docs`) on `bok-verify`; CI pending push.
- [x] 3.2 Update [`docs/api.md`][api-md], [`2026-12-23-bok-architecture.md`][arch-md],
  and add a `.changeset/` fragment for `bok` `0.0.5`.
  - Verify: `mise run check:docs`, `mise run specs`, and `mise run specs:budget`
    pass cleanly.
  - Evidence (2026-12-28 UTC): Updated docs, decision log, and changeset;
    `check:docs`, `specs`, `specs:budget`, and `check:repo` all green.

[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[bok-schema-rs]: ../../../codegen/src/schema/bok.rs
[codegen-main]: ../../../codegen/src/main.rs
[bok-schema-json]: ../../../generated/schemas/bok.schema.json
[policies-rs]: ../../../crates/macros/src/syntax/attr/policies.rs
[parse-rs]: ../../../crates/macros/src/syntax/attr/parse.rs
[enum-str-rs]: ../../../crates/macros/src/enum_str.rs
[emit-rs]: ../../../crates/macros/src/enum_str/emit.rs
[config-rs]: ../../../crates/macros/src/syntax/config.rs
[reader-rs]: ../../../crates/macros/src/syntax/config/reader.rs
[config-emit-rs]: ../../../codegen/src/render/config/emit.rs
[it-enum-str]: ../../../crates/bok/tests/it/enum_str.rs
[config-tests]: ../../../crates/macros/src/syntax/config/tests.rs
[api-md]: ../../../docs/api.md
[arch-md]: ../../decisions/2026-12-23-bok-architecture.md
