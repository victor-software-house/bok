# bok

Rust struct and enum ergonomics between `bon` and Lombok.

`bok` pairs compile-time typestate builders, consuming `with_*` updates,
borrowed readers, `#![no_std]` enum string codecs, partial overlay structs, and
compile-time TOML/YAML defaults under one `#[bok(...)]` attribute.

## Install

```sh
cargo add bok
```

Enable compile-time defaults only when needed:

```sh
cargo add bok --features defaults-toml
```

## Example

```rust
use core::time::Duration;
use bok::{Builder, Getters, With};

#[derive(Clone, Debug, Default, PartialEq, Eq, With, Getters)]
pub struct HttpConfig {
    pub timeout: Duration,
    pub allow_private_hosts: bool,
    pub user_agent: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Builder, Getters)]
pub struct AppConfig {
    pub host: String,
    #[bok(nested, default)]
    pub http: HttpConfig,
}

let cfg = AppConfig::builder()
    .host("api.example.com")
    .http(|http| {
        http.with_timeout(Duration::from_secs(5))
            .with_allow_private_hosts()
            .with_user_agent("bok/0.1")
    })
    .build();

let staged = cfg.to_builder().host("staging.example.com").build();
assert_eq!(staged.host(), "staging.example.com");
```

## Features

- `builder`: `#[derive(Builder)]`, `.to_builder()`, and `#[bok::builder]` on functions and inherent `impl` blocks.
- `with`: `#[derive(With)]` for consuming `with_*` updates, nested `FnOnce` transforms, and flag toggles.
- `getters`: `#[derive(Getters)]` for `foo()` and `foo_mut()` readers with no `get_` prefix.
- `enum-str`: `#[derive(EnumStr)]` for `const fn as_str`, `Display`, `FromStr`, and structured `ParseEnumError`.
- `partial`: `#[derive(Partial)]` for companion `Partial<Name>` overlay structs with `apply_to`, `merge`, and `is_empty`.
- `defaults-toml`, `defaults-yaml`, `defaults`: `#[derive(Defaults)]` loads TOML and YAML defaults at compile time.

## Documentation

- Crate API docs: [docs.rs/bok](https://docs.rs/bok)
- Full option tables and examples: [docs/api.md](docs/api.md)

## Development

Run checks through mise:

```sh
mise run verify
```
