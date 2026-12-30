# Design: `EnumStr` serde, `Copy` default, multi-aliases, and workspace config

## 1. `EnumStr` serde emission

`EnumStr` gains explicit trait toggles in [`grammar.toml`][grammar-toml] and
[`config.toml`][config-toml]:

- `serde` / `no_serde`: enable or disable both `Serialize` and `Deserialize`.
- `serialize` / `no_serialize`: enable or disable `Serialize`.
- `deserialize` / `no_deserialize`: enable or disable `Deserialize`.
- `serde_crate = <Path>`: override the serde path (default `::serde`).

Conflict checks stay strict and deterministic:

- Combining `serde` or `no_serde` with `serialize`, `no_serialize`,
  `deserialize`, or `no_deserialize` on the same enum or in the same
  `[enum_str]` table fails at compile time.
- Tighter layers may override wider layers.
  For example, workspace config can set `serde = true` while one enum sets
  `#[bok(no_deserialize)]` or `#[bok(no_serde)]`.

Code emission in [`emit.rs`][emit-rs] adds zero dependencies to
[`crates/bok`][bok-toml]:

- `Serialize` calls `#serde_path::Serializer::serialize_str(serializer, ...)`.
- `Deserialize` defines a local `__BokVisitor` that calls `deserialize_str` and
  `<Self::Value>::parse_str(v)` with zero heap allocation.
- Unknown values fail via
  `<__BokE as #serde_path::de::Error>::unknown_variant(v, <Self::Value>::NAMES)`.
- Both impls stay `#![no_std]` and `#![no_implicit_prelude]` clean and forward
  `#[expect(deprecated, ...)]` on deprecated enums.

## 2. Default `Copy` receiver on `EnumStr`

Unit-only enums are one-byte discriminants and derive `Copy` across every
consumer crate.
[`policies.rs`][policies-rs] flips `ReceiverMode::default()` from `Ref` to
`Copy`.
Non-`Copy` unit enums pass `#[bok(no_copy)]` or set `copy = false` in
`[enum_str]`.
For uninhabited enums with zero variants, `AsRef<str>`, `Display`, and
`Serialize` emit `match *self {}` so they compile with or without `Copy`.

## 3. Multi-alias syntax `aliases(...)`

[`grammar.toml`][grammar-toml] adds `aliases("a", "b")` to `VariantAttr` via a
shared `parse_non_empty_str_list` helper in [`parse.rs`][parse-rs].
Empty lists (`aliases()`) and empty literals (`aliases("")`) fail at compile
time with exact token spans.
Every alias flows through `register_token` in [`enum_str.rs`][enum-str-rs], so
duplicate names and case-insensitive clashes report exact spans across
canonical names, `alias`, and `aliases`.

## 4. Workspace config cascade

[`config.rs`][config-rs] resolves configuration from widest to tightest:

1. Built-in defaults in `bok`.
2. Workspace external file (`[workspace.metadata.bok] config = "..."`).
3. Workspace inline `[workspace.metadata.bok]`.
4. Crate external file (`[package.metadata.bok] config = "..."`).
5. Crate inline `[package.metadata.bok]`.
6. Item `#[bok(...)]`, `#[bok(on(...))]`, and field or variant `#[bok(...)]`.

Workspace root discovery in [`reader.rs`][reader-rs] walks up from
`CARGO_MANIFEST_DIR` without shelling out to Cargo:

- If `CARGO_MANIFEST_DIR/Cargo.toml` defines `[workspace]`, it is its own
  workspace root.
- Otherwise, an ancestor `Cargo.toml` with `[workspace]` applies only when the
  crate's relative path is not excluded by `workspace.exclude` and matches
  `workspace.members` when declared.
- Excluded folders (`codegen/`, `bench/`, nested test fixtures) never inherit
  the outer workspace config.

Rebuild tracking (`dep_track`) emits relative `CARGO_MANIFEST_DIR` paths (for
example `../../Cargo.toml`) so build outputs stay reproducible across hosts and
never embed machine paths.
The in-memory config cache stamps every contributing manifest and external
config file.

[grammar-toml]: ../../../codegen/schema/grammar.toml
[config-toml]: ../../../codegen/schema/config.toml
[emit-rs]: ../../../crates/macros/src/enum_str/emit.rs
[bok-toml]: ../../../crates/bok/Cargo.toml
[policies-rs]: ../../../crates/macros/src/syntax/attr/policies.rs
[parse-rs]: ../../../crates/macros/src/syntax/attr/parse.rs
[enum-str-rs]: ../../../crates/macros/src/enum_str.rs
[config-rs]: ../../../crates/macros/src/syntax/config.rs
[reader-rs]: ../../../crates/macros/src/syntax/config/reader.rs
