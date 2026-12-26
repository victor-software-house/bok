# bok API Reference

This document tracks every derive, attribute, default, and override in `bok`.

## Features

All Cargo features are additive.
`bok` compiles with `--no-default-features` in `#![no_std]` mode with zero dependencies.

| Feature | Default | Purpose |
|:--|:--|:--|
| `builder` | Yes | Typestate builders, `.to_builder()`, and `#[bok::builder]` |
| `with` | Yes | Consuming `with_*` updates and nested transforms |
| `getters` | Yes | Readers without a `get_` prefix |
| `enum-str` | Yes | `const fn as_str`, `Display`, `FromStr`, and `ParseEnumError` |
| `defaults-toml` | No | Compile-time TOML defaults via `#[derive(Defaults)]` |
| `defaults-yaml` | No | Compile-time YAML defaults via `#[derive(Defaults)]` |
| `defaults` | No | Enables both `defaults-toml` and `defaults-yaml` |
| `alloc` | Via `std` | Heap helpers in `#![no_std]` builds |
| `std` | Yes | Standard library support |

## `#[derive(With)]`

Generates consuming `self -> Self` update methods on named-field structs.

### Example

```rust
use std::collections::BTreeMap;
use std::time::Duration;
use bok::With;

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
pub struct HttpConfig {
    /// Time to wait for a reply.
    pub timeout: Duration,
    pub allow_private_hosts: bool,
    pub user_agent: Option<String>,
    #[bok(exact)]
    pub host: String,
    #[bok(iter_into)]
    pub headers: BTreeMap<String, String>,
    #[bok(skip)]
    pub internal_id: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
pub struct AppConfig {
    #[bok(nested)]
    pub http: HttpConfig,
    #[bok(with = |secs: u64| Duration::from_secs(secs))]
    pub shutdown_grace: Duration,
}

let cfg = AppConfig::default()
    .with_http(|http| {
        http.with_timeout(Duration::from_secs(10))
            .with_allow_private_hosts()
            .with_user_agent("bok/0.1")
            .with_host(String::from("example.com"))
            .with_headers([("accept", "application/json")])
    })
    .with_shutdown_grace(30);
```

### Smart defaults

- `String` and `PathBuf` (including inside `Option<T>`) accept `impl Into<T>`.
- `bool` fields emit zero-arg toggles (`with_<flag>()` and `without_<flag>()`).
- `Option<T>` fields emit `with_<field>(T)`, `without_<field>()`, and `maybe_<field>(Option<T>)`.
- All other fields take their exact type.
- Every generated method carries `#[must_use]` and synthesized `///` rustdocs.

### Struct options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `into` | Accept `impl Into<T>` on all non-special fields |
| `exact` | Require exact types on all fields (disables `String`/`PathBuf` `Into` default) |
| `flag` | Emit zero-arg toggles for `bool` fields (default) |
| `bool_param` | Emit `with_<flag>(bool)` instead of zero-arg toggles |
| `prefix = "set_"` | Use a custom method prefix instead of `with_` |
| `no_prefix` | Emit bare field names with no prefix |
| `vis = pub(crate)` | Override generated method visibility (defaults to struct visibility) |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `skip` | Omit all update methods for this field |
| `into` / `exact` | Override `impl Into<T>` vs exact type for this field |
| `flag` / `bool_param` | Choose zero-arg toggles or a `bool` parameter for this field |
| `nested` | Emit `FnOnce(T) -> T` update (for `Option<T>`, initializes via `Default` and adds `without_<field>()`) |
| `iter` | Accept `impl IntoIterator<Item = Elem>` (or `(K, V)` for maps) |
| `iter_into` | Accept `IntoIterator` with `impl Into<Elem>` items (or `(Into<K>, Into<V>)`) |
| `with = \|a: T\| ...` | Run a custom typed closure while preserving closure semantics |
| `rename = "stem"` | Change the generated method stem |
| `vis = pub(crate)` | Override visibility for this field's methods |

## `#[derive(EnumStr)]`

Generates string codecs for unit-only enums in `#![no_std]` code with zero allocation.

### Example

```rust
use core::str::FromStr;
use bok::EnumStr;

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumStr)]
pub enum OutputFormat {
    Json,
    #[bok(alias = "yml")]
    Yaml,
    #[bok(rename = "ndjson")]
    JsonLines,
    Http2Stream,
}

assert_eq!(OutputFormat::Http2Stream.as_str(), "http2-stream");
assert_eq!(OutputFormat::from_str("yml"), Ok(OutputFormat::Yaml));
assert_eq!(OutputFormat::NAMES, &["json", "yaml", "ndjson", "http2-stream"]);
```

### Generated items

- `pub const VARIANTS: &'static [Self]` in declaration order.
- `pub const NAMES: &'static [&'static str]` of canonical names.
- `pub const fn as_str(&self) -> &'static str`.
- `AsRef<str>`, `Display` (unless `no_display`), and `FromStr<Err = bok::ParseEnumError>` (unless `no_from_str`).
- Compile-time rejection of duplicate canonical names and conflicting aliases.

### Enum options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `rename_all = "..."` | Case style: `kebab-case` (default), `snake_case`, `SCREAMING_SNAKE_CASE`, `SCREAMING-KEBAB-CASE`, `camelCase`, `PascalCase`, `lowercase`, `UPPERCASE` |
| `case_insensitive` | Match ASCII case-insensitively in `FromStr` |
| `no_display` | Skip generating `Display` |
| `no_from_str` | Skip generating `FromStr` |
| `vis = pub(crate)` | Override visibility of `VARIANTS`, `NAMES`, and `as_str` |
| `crate = path` | Override the `::bok` path used for `ParseEnumError` |

### Variant options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `rename = "wire"` | Set an exact canonical string name |
| `alias = "alt"` | Accept an extra string in `FromStr` (repeatable) |

### Structured errors and i18n (`ParseEnumError`)

`ParseEnumError` stores structured data instead of pre-built English text:

- `reason()` and `code()`: `ParseEnumReason::EmptyInput` (`"bok.enum_str.empty_input"`) or `ParseEnumReason::UnknownVariant` (`"bok.enum_str.unknown_variant"`) for Fluent, `rust-i18n`, or API catalogs.
- `enum_name()`: Rust enum name.
- `input()` and `input_truncated()`: bounded 48-byte inline preview (zero allocation, `Copy`, `#![no_std]`).
- `expected()`: static slice of canonical names.
- `case_sensitivity()`: `CaseSensitivity::Sensitive` or `CaseSensitivity::Insensitive`.
- `suggestion()`: closest canonical variant name for short typos, computed with zero heap allocation.
- `sanitized_input()`: quotes the preview and escapes control, bidi, format, and combining characters via `char::escape_debug()` for safe terminal and log output.
- `display_with(&formatter)`: deferred rendering with any `ParseEnumFormatter` (`DefaultEnumFormatter`, `UserEnumFormatter`, or a custom locale formatter).

```rust
use core::fmt;
use core::str::FromStr;
use bok::{EnumStr, ParseEnumError, ParseEnumFormatter, UserEnumFormatter};

struct CatalogFormatter<'a> {
    unknown_label: &'a str,
    hint_prefix: &'a str,
}

impl ParseEnumFormatter for CatalogFormatter<'_> {
    fn fmt_error(&self, err: &ParseEnumError, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.unknown_label)?;
        if let Some(input) = err.sanitized_input() {
            write!(f, " {input}")?;
        }
        if let Some(hint) = err.suggestion() {
            write!(f, "; {} `{hint}`?", self.hint_prefix)?;
        }
        Ok(())
    }
}

let err = OutputFormat::from_str("jsno").unwrap_err();

// Default developer message includes type, input, typo hint, and allowed list.
let _dev = err.to_string();

// End-user message omits the Rust enum type name.
let _user = err.display_with(&UserEnumFormatter).to_string();

// Custom catalog / i18n message:
let catalog = CatalogFormatter {
    unknown_label: "unrecognized option",
    hint_prefix: "try",
};
let _custom = err.display_with(&catalog).to_string();
```

## `#[derive(Defaults)]`

Injects struct defaults from a declarative TOML or YAML file at compile time.
Parsing runs strictly inside the proc-macro using optional feature-gated crates (`toml_edit` or `saphyr`), so the final binary carries zero parser code.

### Example (TOML `const` defaults)

```rust
use core::num::NonZeroU16;
use core::time::Duration;
use bok::Defaults;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Defaults)]
#[bok(file = "defaults.toml", section = "service", const_defaults)]
pub struct ServiceDefaults {
    pub name: &'static str,
    pub port: u16,
    pub timeout: Duration,
    pub max_conns: NonZeroU16,
    pub allowed_hosts: &'static [&'static str],
}

const PORT: u16 = ServiceDefaults::DEFAULTS.port;
```

### Example (YAML with dot keys, nested defaults, and `With`)

```rust
use std::collections::BTreeMap;
use std::time::Duration;
use bok::{Defaults, With};

#[derive(Clone, Debug, PartialEq, Eq, Defaults, With)]
#[bok(file = "defaults.yaml", section = "http")]
pub struct HttpDefaults {
    pub host: String,
    #[bok(key = "timeouts.connect")]
    pub connect_timeout: Duration,
    pub tags: Vec<String>,
    pub headers: BTreeMap<String, String>,
    #[bok(default = 3_u8)]
    pub retries: u8,
}
```

### Struct options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `file = "path"` | Required path relative to `CARGO_MANIFEST_DIR`; tracked via `include_bytes!` |
| `format = "toml"` / `"yaml"` | Override format auto-detection from extension |
| `section = "a.b"` | Read defaults from a nested table or mapping |
| `const_defaults` | Emit `pub const DEFAULTS: Self` and `pub const fn defaults() -> Self` |
| `const_name = "NAME"` | Customize the generated `const` name |
| `fn_name = "preset"` | Customize the generated constructor function name |
| `no_default_impl` | Emit only the named constructor without `impl Default` |
| `allow_unknown` | Allow extra keys in the same section instead of rejecting them |
| `vis = pub(crate)` | Override visibility of generated `const` and constructor items |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `key = "a.b"` | Read a nested dot-path key instead of the field name |
| `nested` | Delegate to `<FieldType>::default()` (or `::DEFAULTS` in `const_defaults` mode) |
| `with = \|raw: T\| ...` | Validate the raw value as `T` at compile time and transform it |
| `default` / `default = expr` | Fallback when the key is omitted from the file |
| `skip` | Ignore the file and use `Default::default()` (or explicit `default = expr`) |

## `#[derive(Getters)]`

Generates field readers on named-field structs without a `get_` prefix.

### Example

```rust
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use bok::{Getters, With};

#[derive(Clone, Debug, Default, PartialEq, Eq, With, Getters)]
#[bok(with(prefix = "set_"))]
pub struct ClientConfig {
    timeout: Duration,
    host: String,
    ca_bundle: PathBuf,
    ports: Vec<u16>,
    user_agent: Option<String>,
    #[bok(deref)]
    boxed_name: Box<str>,
    #[bok(mut, iter_into)]
    headers: BTreeMap<String, String>,
    #[bok(getters(skip))]
    write_only: usize,
}

let mut cfg = ClientConfig::default()
    .set_timeout(Duration::from_secs(10))
    .set_host("api.example.com")
    .set_ca_bundle("/etc/ssl/cert.pem")
    .set_ports(vec![80, 443])
    .set_user_agent("bok/0.1")
    .set_boxed_name(Box::from("client"));

assert_eq!(cfg.timeout(), Duration::from_secs(10));
assert_eq!(cfg.host(), "api.example.com");
assert_eq!(cfg.ca_bundle(), Path::new("/etc/ssl/cert.pem"));
assert_eq!(cfg.ports(), &[80, 443]);
assert_eq!(cfg.user_agent(), Some("bok/0.1"));
assert_eq!(cfg.boxed_name(), "client");
cfg.headers_mut().insert(String::from("accept"), String::from("application/json"));
```

### Smart defaults

- Well-known `Copy` value types (`bool`, numbers, `char`, `NonZero*`, `Duration`, `IpAddr`, `SocketAddr`) return by value (`const fn`).
- References (`&'a T`) return `&'a T` directly (`const fn`).
- `String` returns `&str`, `PathBuf` returns `&Path`, and `Vec<T>` returns `&[T]`.
- `Option<T>` returns `Option<T>` for `Copy` or `&'a T`, `Option<&str>` / `Option<&Path>` / `Option<&[U]>` for strings, paths, and vecs, and `Option<&T>` otherwise.
- All other fields return `&T` (`const fn`).
- Combine derives cleanly with scoped blocks: `#[bok(with(...))]`, `#[bok(getters(...))]`, and `#[bok(defaults(...))]`.

### Struct and field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `copy` | Return `T` by value (for custom `Copy` types) |
| `ref` / `exact` | Return exact `&T` instead of a deref or copy view |
| `deref` | Return `&<T as Deref>::Target` |
| `mut` / `no_mut` | Emit or suppress `<field>_mut(&mut self) -> &mut T` |
| `prefix = "get_"` | Add a custom prefix (default is no prefix) |
| `rename = "stem"` | Change the getter and `<stem>_mut` method name |
| `vis = pub(crate)` | Override generated method visibility |
| `skip` | Omit getters for this field (use `getters(skip)` to skip only getters) |

## Planned in This Stack

- `#[derive(Builder)]` + `.to_builder()` (`builder` feature)
- `#[bok::builder]` for functions and methods (`builder` feature)
