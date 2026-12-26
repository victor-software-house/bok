# bok

Rust struct and enum ergonomics between `bon` and Lombok.

## Scope

`bok` gives one shared `#[bok(...)]` attribute language across four modular derives:

- `Builder`: typestate struct and function builders with native `to_builder`.
- `With`: consuming `with_*` updates, nested `FnOnce` transforms, and flag toggles.
- `Getters`: idiomatic readers (`foo()`, `foo_mut()`) without `get_` prefixes.
- `EnumStr`: `const fn as_str`, `Display`, and `FromStr` for unit enums.

See [the API reference](docs/api.md) for defaults, attributes, and examples.

## Workspace layout

- `crates/bok`: `no_std` public facade crate and compile-time typestate markers.
- `crates/macros`: procedural macros behind additive features (`builder`, `with`, `getters`, `enum-str`).

## Development

Run checks through mise:

```sh
mise run verify
```
