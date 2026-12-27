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
- `bool` fields emit zero-arg toggles (`with_<flag>()`, `without_<flag>()`) plus a `set_<flag>(bool)` setter (opt out with `no_bool_setter`).
- `Option<T>` fields emit `with_<field>(T)`, `without_<field>()`, and `maybe_<field>(Option<T>)`.
- Field `#[cfg(...)]` attributes forward onto generated methods.
- Every generated method carries `#[must_use]` and synthesized `///` rustdocs.
- Combine multiple derives on one struct with scoped blocks: `#[bok(with(...))]`, `#[bok(getters(...))]`, `#[bok(builder(...))]`, and `#[bok(defaults(...))]`.

### Struct options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `into` | Accept `impl Into<T>` on all non-special fields |
| `exact` | Require exact types on all fields (disables `String`/`PathBuf` `Into` default) |
| `flag` | Emit zero-arg toggles for `bool` fields (default) |
| `bool_param` | Emit `with_<flag>(bool)` instead of zero-arg toggles |
| `no_bool_setter` | Omit `set_<flag>(bool)` on flag fields |
| `const_fn` | Emit `const fn` update methods for `Copy` / non-heap fields |
| `nested` | Default every non-special composite field to nested `FnOnce(T) -> T` updates (opt out with `no_nested`; add field-level `#[bok(nested)]` on `Option<T>`) |
| `on(TypePattern, ...)` | Apply policies (`into`, `exact`, `flag`, `bool_param`, `iter`, `iter_into`, `no_bool_setter`) to matching field types |
| `prefix = "set_"` | Use a custom method prefix instead of `with_` |
| `no_prefix` | Emit bare field names with no prefix |
| `vis = pub(crate)` | Override generated method visibility (defaults to struct visibility) |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `skip` | Omit all update methods for this field |
| `into` / `exact` | Override `impl Into<T>` vs exact type for this field |
| `flag` / `bool_param` | Choose zero-arg toggles or a `bool` parameter for this field |
| `no_bool_setter` | Omit `set_<flag>(bool)` for this flag field |
| `nested` / `no_nested` | Enable or opt out of `FnOnce(T) -> T` update (for `Option<T>`, initializes via `Default` and adds `without_<field>()`) |
| `iter` | Accept `impl IntoIterator<Item = Elem>` (or `(K, V)` for maps) |
| `iter_into` | Accept `IntoIterator` with `impl Into<Elem>` items (or `(Into<K>, Into<V>)`) |
| `push = "name"` / `push_into = "name"` | Add a single-element sequence or set accumulator method |
| `insert = "name"` / `insert_into = "name"` | Add a single-entry map accumulator method |
| `with = \|a: T\| ...` | Run a custom typed closure; returns `Result<Self, E>` when the closure returns `Result` and the field type is not `Result` |
| `with = path` | Use `FromIterator::from_iter`, `From::from`, `TryFrom::try_from`, `FromStr::from_str`, or `Clone::clone` |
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
- `pub const ALL_NAMES: &'static [&'static str]` of canonical names and aliases.
- `pub const fn as_str(&self) -> &'static str` (or `as_str(self)` with `#[bok(copy)]`).
- `pub const fn parse_str(input: &str) -> Option<Self>` for compile-time and runtime matching.
- `AsRef<str>`, `Display` (unless `no_display`), and `FromStr<Err = bok::ParseEnumError>` (unless `no_from_str`, or custom `err = Type`).
- Compile-time rejection of duplicate canonical names and conflicting aliases.

### Enum options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `rename_all = "..."` | Case style: `kebab-case` (default), `snake_case`, `SCREAMING_SNAKE_CASE`, `SCREAMING-KEBAB-CASE`, `camelCase`, `PascalCase`, `lowercase`, `UPPERCASE` |
| `case_insensitive` | Match ASCII case-insensitively in `parse_str` and `FromStr` |
| `trim` | Trim leading and trailing ASCII whitespace in `parse_str` and `FromStr` |
| `copy` | Emit `pub const fn as_str(self)` by value for `Copy` enums |
| `err = MyError` | Convert `ParseEnumError` via `From` in `FromStr` |
| `no_display` | Skip generating `Display` |
| `no_from_str` | Skip generating `FromStr` |
| `vis = pub(crate)` | Override visibility of `VARIANTS`, `NAMES`, `ALL_NAMES`, `as_str`, and `parse_str` |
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
| `fn_name = "preset"` | Customize the constructor name (emitted alongside `Default` in runtime mode too) |
| `no_default_impl` | Emit only the named constructor without `impl Default` (named `defaults` unless `fn_name` is set) |
| `allow_unknown` | Allow extra keys in the same section instead of rejecting them |
| `vis = pub(crate)` | Override visibility of generated `const` and constructor items (emits the runtime constructor, named `defaults` unless `fn_name` is set) |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `key = "a.b"` | Read a nested dot-path key instead of the field name |
| `nested` | Delegate to `<FieldType>::default()` (or `::DEFAULTS` in `const_defaults` mode; nested types must implement `Default` or `const_defaults`) |
| `inline` | Emit a struct literal from a nested table, `[[array_of_tables]]` (`&'static [T]`, `Vec<T>`, `[T; N]`), `BTreeMap`/`HashMap` of structs, or `Option<T>` |
| `inline(default)` | Same as `inline`, adding `..Default::default()` on each runtime struct literal |
| `with = \|raw: T\| ...` | Validate the raw value as `T` at compile time and transform it |
| `default` / `default = expr` | Fallback when the key is omitted from the file |
| `skip` | Ignore the file and use `Default::default()` (or explicit `default = expr`) |

Also supports `Box<str>` and `VecDeque<T>` in runtime mode.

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
| `mut` / `no_mut` | Emit or suppress `const fn <field>_mut(&mut self) -> &mut T` |
| `prefix = "get_"` | Add a custom prefix (default is no prefix) |
| `suffix = "_val"` | Add a custom suffix before `_mut` |
| `rename = "stem"` | Change the getter and `<stem>_mut` method name |
| `vis = pub(crate)` | Override generated method visibility |
| `skip` | Omit getters for this field (use `getters(skip)` to skip only getters) |

Field `#[cfg(...)]` attributes forward onto generated getter methods.

## `#[derive(Builder)]`

Generates a compile-time typestate builder and `.to_builder()` on named-field structs.
Unset slots store `()` (zero bytes) and set slots store `T` directly through `bok::state::FieldSlot`, so generated `build()` and `to_builder()` methods require no `Option::unwrap`, no `panic!`, and no `unsafe`.

### Example

```rust
use std::collections::BTreeMap;
use std::path::PathBuf;
use bok::{Builder, With};

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
pub struct TlsConfig {
    pub allow_insecure: bool,
    pub min_version: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Builder)]
pub struct ClientConfig {
    pub host: String,
    pub port: u16,
    pub allow_private_hosts: bool,
    pub user_agent: Option<String>,
    pub ca_bundle: PathBuf,
    #[bok(default = 3_u8)]
    pub retries: u8,
    #[bok(nested, default)]
    pub tls: TlsConfig,
    #[bok(iter_into, default)]
    pub headers: BTreeMap<String, String>,
    #[bok(skip, default = 1_usize)]
    pub generation: usize,
}

let cfg = ClientConfig::builder()
    .host("api.example.com")
    .port(443)
    .ca_bundle("/etc/ssl/cert.pem")
    .allow_private_hosts()
    .user_agent("bok/0.1")
    .tls(|tls| tls.with_min_version("1.3"))
    .headers([("accept", "application/json")])
    .build();

// Round-trip through `.to_builder()` to modify selected fields while
// preserving everything else (including `#[bok(skip)]` fields).
let staged = cfg
    .to_builder()
    .host("staging.example.com")
    .without_allow_private_hosts()
    .tls(TlsConfig::with_allow_insecure)
    .build();

assert_eq!(staged.host, "staging.example.com");
assert_eq!(staged.port, 443);
assert!(!staged.allow_private_hosts);
assert_eq!(staged.generation, 1);
```

### Smart defaults

- `#[must_use]`, synthesized `///` rustdocs, and `fmt::Debug` (with zero `T: Debug` bounds) are generated automatically.
- Required fields must be set before calling `.build()`; setting the same field twice is rejected at compile time unless `overwritable` is set.
- `String` and `PathBuf` fields default to `impl Into<T>`, overridable via `exact` or `into`.
- `bool` fields default to optional zero-arg toggles (`<field>()`, `without_<field>()`, and `set_<flag>(bool)`, defaulting to `false`), overridable via `bool_param`, `required`, or `no_bool_setter`.
- `Option<T>` fields default to optional `None` with `<field>(T)`, `maybe_<field>(Option<T>)`, and `without_<field>()`, overridable via `required`.
- `.to_builder(self)` returns a builder in `AllSet` (`PreSet<M>` slots): calling `.build()` immediately works, and any field may be overridden cleanly.
- Field `#[cfg(...)]` attributes forward across builder fields, setters, getters, `Debug`, `Clone`, `PartialEq`, and `build()`.

### Struct options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `builder_name = "Name"` | Override the generated builder struct name |
| `state_mod = "mod_name"` | Override the name of the typestate module |
| `start_fn = "name"` | Override the `builder()` entrypoint name |
| `finish_fn = "name"` | Override the `build()` finalizer name |
| `to_builder_fn = "name"` | Override the `to_builder()` method name |
| `no_to_builder` | Omit `.to_builder()` and `AllSet` |
| `const` / `const_fn` | Emit `const fn` builder methods for `Copy` / non-`Drop` field types |
| `default_impl` | Generate `impl Default` delegating to `Self::builder().build()` when all fields have defaults |
| `derive(...)` | Opt in to builder `Clone`, value `Debug`, `PartialEq`, and `Eq` impls |
| `getter` / `no_getter` | Enable or suppress typestate-checked `get_<field>()` readers on the builder |
| `on(TypePattern, ...)` | Apply policies (`into`, `exact`, `flag`, `bool_param`, `required`, `overwritable`, `iter`, `iter_into`, `no_bool_setter`) to matching types |
| `overwritable` | Allow calling setters more than once on the same builder |
| `no_bool_setter` | Omit `set_<flag>(bool)` on flag fields |
| `prefix = "set_"` / `no_prefix` | Add a custom setter prefix inside `#[bok(builder(...))]` (unscoped `prefix` leaves builder setters bare) |
| `into` / `exact` | Override default `impl Into<T>` behavior across fields |
| `flag` / `bool_param` | Override `bool` setter mode across fields |
| `vis = pub(crate)` | Override generated builder, state module, and method visibility |
| `crate = path` | Override the `::bok` path used for `bok::state` |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `start_fn` | Pass this field positionally to `builder(...)` instead of a setter |
| `required` | Require `Option<T>` or `bool` fields to be set explicitly before `.build()` |
| `into` / `exact` | Accept `impl Into<T>` or require exact `T` |
| `flag` / `bool_param` | Emit zero-arg toggles or a required `bool` parameter |
| `no_bool_setter` | Omit `set_<flag>(bool)` for this flag field |
| `default` / `default = expr` | Make field optional with `Default::default()` or custom fallback |
| `nested` | Accept `impl FnOnce(T) -> T` (transforms existing value on `to_builder()`) |
| `iter` / `iter_into` | Accept `impl IntoIterator<...>` for collection fields |
| `push = "name"` / `push_into = "name"` | Add a single-element sequence or set accumulator setter |
| `insert = "name"` / `insert_into = "name"` | Add a single-entry map accumulator setter |
| `with = \|a: A, b: B\| ...` | Transform typed arguments; returns `Result<NextBuilder, E>` when the closure returns `Result` and the field type is not `Result` |
| `with = path` | Use `FromIterator::from_iter`, `From::from`, `TryFrom::try_from`, `FromStr::from_str`, or `Clone::clone` |
| `getter` / `getter = "name"` / `getter(...)` / `no_getter` | Emit or configure a typestate-checked reader on the builder (`copy`, `ref`, `deref`, `name = "..."`, `vis = ...`) |
| `overwritable` | Allow setting this field multiple times |
| `rename = "stem"` | Override setter method name |
| `vis = pub(crate)` | Override visibility of this field's setters |
| `skip` | Omit setters; uses `default` on `builder()` and preserves value on `to_builder()` |
| `field` / `field = expr` | Keep a private mutable builder-local field with no typestate slot or setter (defaults to `Default::default()` or `expr`) |

## `#[bok::builder]`

Generates a compile-time typestate builder for a free function or an inherent `impl` block.
Reuses the same `bok::state::FieldSlot` storage and `#[bok(...)]` parameter options as `#[derive(Builder)]`.

### Free function example

```rust
use std::collections::BTreeMap;

#[bok::builder]
#[must_use]
pub fn connect(
    host: String,
    port: u16,
    allow_insecure: bool,
    #[bok(default = 3_u8)] retries: u8,
    tag: Option<String>,
    #[bok(iter_into, default)] headers: BTreeMap<String, String>,
) -> String {
    format!("{host}:{port} insecure={allow_insecure} retries={retries} tag={tag:?} headers={}", headers.len())
}

let summary = connect()
    .host("api.example.com")
    .port(443)
    .allow_insecure()
    .tag("canary")
    .headers([("accept", "application/json")])
    .call();
```

### Inherent `impl` block example

Place `#[bok::builder]` on the `impl` block and mark each builder method with `#[builder]` (or `#[bok::builder]`).
Plain methods in the same `impl` block pass through as-is.

```rust
pub struct Client {
    base_url: String,
}

#[bok::builder]
impl Client {
    #[builder(finish_fn = "connect")]
    pub fn new(base_url: String) -> Self {
        Self { base_url }
    }

    #[builder]
    pub fn url(&self, path: &str, #[bok(default = 1_u8)] retries: u8, verbose: bool) -> String {
        format!("{}{path}?retries={retries}&verbose={verbose}", self.base_url)
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }
}

let client = Client::new().base_url("https://api.example.com").connect();
let url = client.url().path("/v1/health").verbose().call();
```

### Behavior and defaults

- Elided lifetimes on `&self`, `&mut self`, `impl Foo<'_>`, and reference parameters lift automatically and bind on return types following Rust's elision rules.
- `async fn` builders unpack fields before returning `impl Future`, so the future stays `Send` when its inputs are `Send`.
- `const fn`, `unsafe fn`, `#[track_caller]`, `impl Trait` parameters, return-position `impl Trait` outputs, custom `self` receivers (`Box<Self>`, `Pin<&mut Self>`, `Arc<Self>`), destructured patterns (with `rename`), `_` wildcards, and trait `impl` blocks are supported.
- `#[bok(default = expr)]` expressions evaluate inside the function or `async` block body, so `.await`, `?`, and `self` work directly.
- `#[must_use]` on the original function is preserved on `.call()`, so unit-returning (`-> ()`) builders avoid spurious `unused_must_use` warnings.
- Plain `#[cfg(...)]` attributes propagate to every generated item. `#[deprecated]` lands on the entrypoint, while `#[inline]` and `#[cfg_attr(...)]` stay on the function implementation.
- Builder structs for `impl` methods default to `<TypeName><MethodName>Builder` and `<type_name>_<method_name>_builder` to avoid collisions across types in the same module.
- Parameter attributes use `#[bok(...)]` (`start_fn`, `required`, `into`, `exact`, `flag`, `bool_param`, `no_bool_setter`, `default`, `default = expr`, `nested`, `iter`, `iter_into`, `push`, `push_into`, `insert`, `insert_into`, `with = ...`, `getter`, `no_getter`, `overwritable`, `rename`, `vis`, `skip`).

### Attribute options (`#[bok::builder(...)]` / `#[builder(...)]`)

| Option | Effect |
|:--|:--|
| `builder_name = "Name"` | Override the generated builder struct name |
| `state_mod = "mod_name"` | Override the name of the typestate module |
| `start_fn = "name"` | Override the builder entrypoint function or method name |
| `finish_fn = "name"` | Override the default `call` finalizer name |
| `const` / `const_fn` | Emit a `const fn` builder (inferred automatically on `const fn` items) |
| `into_future` / `into_future(local)` | Implement `IntoFuture` on `async fn` builders (`Send` by default, or `!Send` with `local`) |
| `derive(...)` | Opt in to builder `Clone`, value `Debug`, `PartialEq`, and `Eq` impls |
| `getter` / `no_getter` | Enable or suppress typestate-checked `get_<param>()` readers on the builder |
| `on(TypePattern, ...)` | Apply policies to matching parameter types |
| `overwritable` | Allow calling setters more than once on the same builder |
| `no_bool_setter` | Omit `set_<flag>(bool)` on flag parameters |
| `prefix = "set_"` / `no_prefix` | Add a custom setter prefix or keep bare parameter names (default) |
| `into` / `exact` | Override default `impl Into<T>` behavior across parameters |
| `flag` / `bool_param` | Override `bool` setter mode across parameters |
| `vis = pub(crate)` | Override visibility of generated builder, state module, and methods |
| `crate = path` | Override the `::bok` path used for `bok::state` |
