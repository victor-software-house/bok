# bok API Reference

This document tracks every derive, attribute, crate-level setting, default, and override in `bok`.

## Features

All Cargo features are additive.
`bok` compiles with `--no-default-features` in `#![no_std]` mode with zero dependencies.

| Feature | Default | Purpose |
|:--|:--|:--|
| `builder` | Yes | Typestate builders, `.to_builder()`, and `#[bok::builder]` |
| `with` | Yes | Consuming `with_*` updates and nested transforms |
| `getter` | Yes | Readers without a `get_` prefix |
| `enum-str` | Yes | `const fn as_str`, `Display`, `FromStr`, and `ParseEnumError` |
| `partial` | Yes | Companion `Partial<Name>` overlay structs with `apply_to`, `merge`, and `is_empty` |
| `defaults-toml` | No | Compile-time TOML defaults via `#[derive(Defaults)]` |
| `defaults-yaml` | No | Compile-time YAML defaults via `#[derive(Defaults)]` |
| `defaults` | No | Enables both `defaults-toml` and `defaults-yaml` |
| `alloc` | Via `std` | Heap helpers in `#![no_std]` builds |
| `std` | Yes | Standard library support |

## Workspace and crate defaults (`[workspace.metadata.bok]`, `[package.metadata.bok]`)

Set workspace defaults in the workspace root `Cargo.toml` under `[workspace.metadata.bok]`, or crate defaults under `[package.metadata.bok]`.
Either table can point to a relative file with `config = "bok.toml"`.
External files and enclosing workspace manifests are tracked for rebuilds via relative `include_bytes!` hooks, and absolute or `..` paths are rejected.
Standalone `bok.toml` files can validate against [`generated/schemas/bok.schema.json`](../generated/schemas/bok.schema.json).

Workspace config applies only to crates that belong to the enclosing `[workspace]` (`members` and `exclude` are respected; excluded directories like `codegen/` or `bench/` never inherit outer workspace settings).
Published crates should keep crate-local `[package.metadata.bok]` or `bok.toml` because `cargo package` tarballs omit workspace-root metadata.

Precedence flows from broadest to narrowest: built-in defaults → workspace external `bok.toml` → workspace `[workspace.metadata.bok]` → crate external `bok.toml` → crate `[package.metadata.bok]` → item `#[bok(...)]` → `#[bok(on(...))]` → field or variant `#[bok(...)]`.

```toml
[workspace.metadata.bok]
config = "bok.toml" # optional external config file
into = "smart"      # "smart" | "into" | "exact"
bool = "flag"       # "flag" | "param"
const = false
crate = "::bok"
copy_types = ["TenantId", "Timestamp"]

[workspace.metadata.bok.with]
prefix = "with_"    # or no_prefix = true
into = "smart"
bool = "flag"
const = false
nested = false

[workspace.metadata.bok.builder]
setter_prefix = "set_"  # or no_setter_prefix = true
getter_prefix = "get_"  # or no_getter_prefix = true
into = "smart"
bool = "flag"
const = false
overwritable = false
getter = false
to_builder = true
default = false

[workspace.metadata.bok.getter]
no_prefix = true    # or prefix = "get_"
no_suffix = true    # or suffix = "_val"
return = "smart"    # "smart" | "copy" | "ref" | "deref"
mut = false

[workspace.metadata.bok.defaults]
const = false
default = true
allow_unknown = false

[workspace.metadata.bok.enum_str]
rename_all = "kebab-case"
case_insensitive = false
trim = false
copy = true
display = true
from_str = true
serde = false           # or set serialize / deserialize individually
serde_crate = "::serde"

[workspace.metadata.bok.partial]
prefix = "Partial"  # or no_prefix = true
no_suffix = true    # or suffix = "Patch"
default = true
wrap_option = false
derives = ["Clone", "Debug", "PartialEq", "Eq"]
```

Unknown keys, empty affixes, conflicting `prefix`/`no_prefix` pairs, bare `prefix`/`no_prefix` under `[*.builder]`, and overlapping `serde` with `serialize`/`deserialize` in the same `[*.enum_str]` table fail at compile time with typo suggestions.
`copy_types` merges additively across workspace and crate layers for both `#[derive(Getter)]` and `Builder` `#[bok(builder(getter))]` readers.

## Shared attribute rules

- **Strict per-derive scoping:** Affixes (`prefix`, `suffix`, `setter_prefix`, `getter_prefix`, and their `no_*` forms), field selection (`only`, `except`), field-level `skip`/`rename`/`vis`, builder `getter`/`no_getter`, and `preset(...)` belong inside their owning scope.
  Write them inside `#[bok(with(...))]`, `#[bok(getter(...))]`, `#[bok(builder(...))]`, `#[bok(defaults(...))]`, or `#[bok(partial(...))]`.
- **Unified field selection (`only` / `except`):** Every struct derive supports mutually exclusive `#[bok(<derive>(only(a, b)))]`, `#[bok(<derive>(only))]` paired with bare `#[bok(<derive>)]` field markers, and `#[bok(<derive>(except(a, b)))]`.
- **Explicit builder affixes:** `Builder` and `#[bok::builder]` always use explicit `setter_prefix`/`no_setter_prefix` and `getter_prefix`/`no_getter_prefix`, never ambiguous bare `prefix`/`no_prefix`.
- **No empty affixes:** `""` is rejected at compile time; use `no_prefix`, `no_suffix`, `no_setter_prefix`, or `no_getter_prefix` instead.
- **Orthogonal policies:** `into` and `exact` control setter inputs only; `copy`, `ref`, and `deref` control what getters return.
- **Unified toggles:** `const`/`no_const` works uniformly across `Builder`, `#[bok::builder]`, `With` (both struct-level and per-field `with(const)`/`with(no_const)`), and `Defaults`; `default`/`no_default` toggles `impl Default` symmetrically across `Builder`, `Defaults`, and `Partial`.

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
    #[bok(iter)]
    pub headers: BTreeMap<String, String>,
    #[bok(with(skip))]
    pub internal_id: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, With)]
pub struct AppConfig {
    #[bok(nested)]
    pub http: HttpConfig,
    #[bok(map = |secs: u64| Duration::from_secs(secs))]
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
- `bool` fields emit zero-arg toggles (`with_<flag>()` and `without_<flag>()`) only; opt into `with_<flag>(bool)` with `#[bok(bool_param)]`.
- `Option<T>` fields emit `with_<field>(T)`, `without_<field>()`, and `maybe_<field>(Option<T>)`.
- Field `#[cfg(...)]` attributes forward onto generated methods.
- Every generated method carries `#[must_use]` and synthesized `///` rustdocs.
- Combine multiple derives on one struct with scoped blocks: `#[bok(with(...))]`, `#[bok(getter(...))]`, `#[bok(builder(...))]`, `#[bok(defaults(...))]`, and `#[bok(partial(...))]`.

### Struct options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `into` / `exact` | Accept `impl Into<T>` or require exact types on all non-special fields |
| `flag` / `bool_param` | Emit zero-arg toggles (default) or `bool` parameter setters |
| `const` / `no_const` | Emit `const fn` update methods for `Copy` / non-heap fields |
| `nested` / `no_nested` | Default composite fields to nested `FnOnce(T) -> T` updates (opt out per field with `no_nested`) |
| `on(TypePattern, ...)` | Apply policies (`into`, `exact`, `flag`, `bool_param`, `iter`, `try_into`, `from_str`, `clone`) to matching field types |
| `with(prefix = "set_")` / `with(no_prefix)` | Override the default `with_` method prefix |
| `with(only(...))` / `with(only)` / `with(except(...))` | Select which fields receive `With` methods |
| `vis = pub(crate)` | Override generated method visibility (defaults to struct visibility) |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `with` | Bare marker selecting this field under `#[bok(with(only))]` |
| `with(skip)` | Omit all `With` methods for this field |
| `with(const)` / `with(no_const)` | Emit or suppress `const fn` for this field independently of struct-level `const` |
| `into` / `exact` | Override `impl Into<T>` vs exact type for this field |
| `flag` / `bool_param` | Choose zero-arg toggles or a `bool` parameter for this field |
| `nested` / `no_nested` | Enable or opt out of `FnOnce(T) -> T` update (for `Option<T>`, initializes via `Default` and adds `without_<field>()`) |
| `iter` | Accept `impl IntoIterator<...>` honoring smart `Into`, `into`, and `exact` |
| `each = "name"` / `each(name = "name", into \| exact)` | Add a single-element accumulator for any known sequence, set, or map; inherits the field policy by default, or overrides only the accumulator with `into` or `exact` |
| `try_into` | Accept `impl TryInto<T, Error = E>` and return `Result<Self, E>` |
| `from_str` | Accept `&str`, parse via `FromStr`, and return `Result<Self, <T as FromStr>::Err>` |
| `clone` | Accept `&T` and store `Clone::clone(value)` |
| `map = \|a: T\| ...` | Run a custom typed closure; returns `Result<Self, E>` when the closure returns `Result` and the field type is not `Result` |
| `with(prefix = "...")` / `with(no_prefix)` | Override the prefix for this field |
| `with(rename = "stem")` | Change the generated method stem |
| `with(vis = pub(crate))` | Override visibility for this field's methods |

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
- `pub const fn as_str(self) -> &'static str` (or `as_str(&self)` with `#[bok(no_copy)]`).
- `pub const fn parse_str(input: &str) -> Option<Self>` for compile-time and runtime matching.
- `AsRef<str>`, `Display` (unless `no_display`), and `FromStr<Err = bok::ParseEnumError>` (unless `no_from_str`, or custom `err = Type`).
- Optional `serde::Serialize` and zero-allocation `serde::Deserialize` (`#[bok(serde)]`, `#[bok(serialize)]`, `#[bok(deserialize)]`) sharing `parse_str`, `trim`, `case_insensitive`, and all aliases with zero new dependencies on `bok`.
- Compile-time rejection of duplicate canonical names and conflicting aliases.

### Enum options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `rename_all = "..."` | Case style: `kebab-case` (default), `snake_case`, `SCREAMING_SNAKE_CASE`, `SCREAMING-KEBAB-CASE`, `camelCase`, `PascalCase`, `lowercase`, `UPPERCASE` |
| `case_insensitive` / `case_sensitive` | Toggle ASCII case-insensitive matching in `parse_str`, `FromStr`, and `Deserialize` |
| `trim` / `no_trim` | Toggle trimming of leading and trailing ASCII whitespace |
| `copy` / `no_copy` | Emit `as_str(self)` by value (default) or `as_str(&self)` by reference |
| `err = MyError` | Convert `ParseEnumError` via `From` in `FromStr` |
| `display` / `no_display` | Emit or skip `Display` |
| `from_str` / `no_from_str` | Emit or skip `FromStr` |
| `serde` / `no_serde` | Emit or skip both `serde::Serialize` and `serde::Deserialize` |
| `serialize` / `no_serialize` | Emit or skip `serde::Serialize` |
| `deserialize` / `no_deserialize` | Emit or skip zero-allocation `serde::Deserialize` |
| `serde_crate = path` | Override the `::serde` path used by generated serde impls |
| `vis = pub(crate)` | Override visibility of `VARIANTS`, `NAMES`, `ALL_NAMES`, `as_str`, and `parse_str` |
| `crate = path` | Override the `::bok` path used for `ParseEnumError` |

### Variant options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `rename = "wire"` | Set an exact canonical string name |
| `alias = "alt"` | Accept an extra string in `parse_str`, `FromStr`, and `Deserialize` (repeatable) |
| `aliases("a", "b")` | Accept a comma-separated list of extra strings (non-empty) |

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
let _dev = err.to_string();
let _user = err.display_with(&UserEnumFormatter).to_string();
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
#[bok(file = "defaults.toml", section = "service", const)]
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

### Example (multiple named presets on one struct)

```rust
use bok::{Defaults, Getter, With};

#[derive(Clone, Debug, PartialEq, Eq, Defaults, With, Getter)]
#[bok(
    defaults(
        file = "src/assets/glyphs.toml",
        preset(section = "unicode", default),
        preset(section = "ascii"),
    ),
    with(no_prefix),
    getter(suffix = "_glyph")
)]
pub struct PromptGlyphs {
    pointer: String,
    done: String,
    #[bok(with(const), getter(rename = "mask_char", no_suffix))]
    mask: char,
}

let uni = PromptGlyphs::unicode(); // also implements Default
let ascii = PromptGlyphs::ascii();
```

### Struct options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `file = "path"` | Path relative to `CARGO_MANIFEST_DIR`; tracked via `include_bytes!` (shared default for `preset(...)` entries when set on `defaults(...)`) |
| `format = "toml"` / `"yaml"` | Override format auto-detection from extension |
| `section = "a.b"` | Read defaults from a nested table or mapping (single-preset mode) |
| `defaults(preset(...))` | Repeatable named preset (`file`, `format`, `section`, `fn_name`, `const_name`, `const`, `default`, `allow_unknown`, `vis`); infers `fn_name` and `const_name` |
| `defaults(only(...))` / `defaults(only)` / `defaults(except(...))` | Select which fields load from files (excluded fields use `Default::default()` or explicit `default = expr`) |
| `const` / `no_const` | Emit `pub const DEFAULTS: Self` and `pub const fn defaults() -> Self` (or per-preset `const` + `const fn`) |
| `const_name = "NAME"` | Customize the generated `const` name |
| `fn_name = "preset"` | Customize the constructor name (emitted alongside `Default` in runtime mode too) |
| `default` / `no_default` | Emit (default) or omit `impl Default` |
| `allow_unknown` / `deny_unknown` | Allow extra keys in the same section or reject them (default) |
| `vis = pub(crate)` | Override visibility of generated `const` and constructor items |

### Field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `defaults` | Bare marker selecting this field under `#[bok(defaults(only))]` |
| `key = "a.b"` | Read a nested dot-path key instead of the field name |
| `nested` | Delegate to `<FieldType>::default()` (or `::DEFAULTS` in `const` mode) |
| `inline` | Emit a struct literal from a nested table, `[[array_of_tables]]` (`&'static [T]`, `Vec<T>`, `[T; N]`), `BTreeMap`/`HashMap` of structs, or `Option<T>` |
| `inline(default)` | Same as `inline`, adding `..Default::default()` on each runtime struct literal |
| `map = \|raw: T\| ...` | Validate the raw value as `T` at compile time and transform it |
| `default` / `default = expr` | Fallback when the key is omitted from the file |
| `defaults(skip)` | Ignore the file and use `Default::default()` (or explicit `default = expr`) |

Also supports `Box<str>` and `VecDeque<T>` in runtime mode.

## `#[derive(Getter)]`

Generates field readers on named-field structs without a `get_` prefix.

### Example

```rust
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;
use bok::{Getter, With};

#[derive(Clone, Debug, Default, PartialEq, Eq, With, Getter)]
#[bok(with(prefix = "set_"))]
pub struct ClientConfig {
    timeout: Duration,
    host: String,
    ca_bundle: PathBuf,
    ports: Vec<u16>,
    user_agent: Option<String>,
    #[bok(deref)]
    boxed_name: Box<str>,
    #[bok(mut, iter)]
    headers: BTreeMap<String, String>,
    #[bok(getter(skip))]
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

- Well-known `Copy` value types (`bool`, numbers, `char`, `NonZero*`, `Duration`, `IpAddr`, `SocketAddr`, plus crate-configured `copy_types`) return by value (`const fn`).
- References (`&'a T`) return `&'a T` directly (`const fn`).
- `String` returns `&str`, `PathBuf` returns `&Path`, and `Vec<T>` returns `&[T]`.
- `Option<T>` returns `Option<T>` for `Copy` or `&'a T`, `Option<&str>` / `Option<&Path>` / `Option<&[U]>` for strings, paths, and vecs, and `Option<&T>` otherwise.
- All other fields return `&T` (`const fn`).
- `exact` on a struct or field applies strictly to setters (`With`/`Builder`) and never disables smart getter views; use `#[bok(ref)]` to force `&T`.

### Struct and field options (`#[bok(...)]`)

| Option | Effect |
|:--|:--|
| `copy` | Return `T` by value (for custom `Copy` types) |
| `ref` | Return exact `&T` instead of a deref or copy view |
| `deref` | Return `&<T as Deref>::Target` |
| `mut` / `no_mut` | Emit or suppress `const fn <field>_mut(&mut self) -> &mut T` |
| `getter(only(...))` / `getter(only)` / `getter(except(...))` | Select which fields receive getters (pair bare `only` with `#[bok(getter)]` on fields) |
| `getter(prefix = "get_")` / `getter(no_prefix)` | Override prefix (default is bare names) |
| `getter(suffix = "_val")` / `getter(no_suffix)` | Override suffix placed before `_mut` |
| `getter(rename = "stem")` | Change the getter and `<stem>_mut` method name |
| `vis = pub(crate)` / `getter(vis = pub(crate))` | Override generated method visibility |
| `getter(skip)` | Omit getters for this field |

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
    #[bok(iter, default)]
    pub headers: BTreeMap<String, String>,
    #[bok(builder(skip), default = 1_usize)]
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
- `bool` fields default to optional zero-arg toggles (`<field>()` and `without_<field>()`, defaulting to `false`), overridable via `bool_param` or `required`.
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
| `to_builder` / `to_builder_fn = "name"` / `no_to_builder` | Emit, rename, or omit `.to_builder()` and `AllSet` |
| `const` / `no_const` | Emit `const fn` builder methods for `Copy` / non-`Drop` field types |
| `default` / `no_default` | Generate or suppress `impl Default` delegating to `Self::builder().build()` |
| `derive(...)` | Opt in to builder `Clone`, value `Debug`, `PartialEq`, and `Eq` impls |
| `builder(getter)` / `builder(no_getter)` | Enable or suppress typestate-checked readers on the builder |
| `builder(only(...))` / `builder(only)` / `builder(except(...))` | Select which fields expose builder setters (excluded fields use `Default::default()` or explicit `default = expr`) |
| `on(TypePattern, ...)` | Apply policies (`into`, `exact`, `flag`, `bool_param`, `required`, `default`, `overwritable`, `no_overwritable`, `iter`, `try_into`, `from_str`, `clone`) to matching types (`on(_, default)` makes all fields optional) |
| `overwritable` / `no_overwritable` | Allow or reject calling setters more than once |
| `builder(setter_prefix = "set_")` / `builder(no_setter_prefix)` | Set or clear the builder setter prefix (default is bare names) |
| `builder(getter_prefix = "read_")` / `builder(no_getter_prefix)` | Set or clear the builder getter prefix (default is `get_`) |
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
| `default` / `default = expr` | Make field optional with `Default::default()` or custom fallback |
| `nested` | Accept `impl FnOnce(T) -> T` (transforms existing value on `to_builder()`) |
| `iter` | Accept `impl IntoIterator<...>` honoring smart `Into`, `into`, and `exact` |
| `each = "name"` / `each(name = "name", into \| exact)` | Add a single-element accumulator for any known sequence, set, or map; inherits the field policy by default, or overrides only the accumulator with `into` or `exact` |
| `try_into` | Accept `impl TryInto<T, Error = E>` and return `Result<NextBuilder, E>` |
| `from_str` | Accept `&str`, parse via `FromStr`, and return `Result<NextBuilder, <T as FromStr>::Err>` |
| `clone` | Accept `&T` and store `Clone::clone(value)` |
| `map = \|a: A, b: B\| ...` | Transform typed arguments; returns `Result<NextBuilder, E>` when the closure returns `Result` and the field type is not `Result` |
| `builder` | Bare marker selecting this field under `#[bok(builder(only))]` |
| `builder(setter_prefix = "...")` / `builder(no_setter_prefix)` | Override the setter prefix for this field |
| `builder(getter)` / `builder(getter = "name")` / `builder(getter(...))` / `builder(no_getter)` | Emit or configure a typestate-checked reader (`copy`, `ref`, `deref`, `name = "..."`, `prefix = "..."`, `no_prefix`, `vis = ...`) |
| `overwritable` / `no_overwritable` | Allow or reject setting this field multiple times |
| `builder(rename = "stem")` | Override setter method stem |
| `builder(vis = pub(crate))` | Override visibility of this field's setters |
| `builder(skip)` | Omit setters; uses `default` on `builder()` and preserves value on `to_builder()` |
| `field` / `field = expr` | Keep a private mutable builder-local field with no typestate slot or setter |

## `#[bok::builder]`

Generates a compile-time typestate builder for a free function, inherent `impl` block, or trait `impl` block.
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
    #[bok(iter, default)] headers: BTreeMap<String, String>,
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
- Parameter attributes use `#[bok(...)]` (`start_fn`, `required`, `into`, `exact`, `flag`, `bool_param`, `default`, `default = expr`, `nested`, `iter`, `each = "..."`, `try_into`, `from_str`, `clone`, `map = |...| ...`, `setter_prefix`, `no_setter_prefix`, `getter`, `no_getter`, `overwritable`, `no_overwritable`, `rename`, `vis`, `skip`).

### Attribute options (`#[bok::builder(...)]` / `#[builder(...)]`)

| Option | Effect |
|:--|:--|
| `builder_name = "Name"` | Override the generated builder struct name |
| `state_mod = "mod_name"` | Override the name of the typestate module |
| `start_fn = "name"` | Override the builder entrypoint function or method name |
| `finish_fn = "name"` | Override the default `call` finalizer name |
| `const` / `no_const` | Emit a `const fn` builder (inferred automatically on `const fn` items) |
| `into_future` / `into_future(local)` / `into_future(send)` | Implement `IntoFuture` on `async fn` builders (`Send` by default, or `!Send` with `local`) |
| `derive(...)` | Opt in to builder `Clone`, value `Debug`, `PartialEq`, and `Eq` impls |
| `builder(getter)` / `builder(no_getter)` | Enable or suppress typestate-checked readers on the builder |
| `builder(only(...))` / `builder(only)` / `builder(except(...))` | Select which fields expose builder setters (excluded fields use `Default::default()` or explicit `default = expr`) |
| `on(TypePattern, ...)` | Apply policies to matching parameter types |
| `overwritable` / `no_overwritable` | Allow or reject calling setters more than once |
| `setter_prefix = "set_"` / `no_setter_prefix` | Set or clear the setter prefix (default is bare parameter names) |
| `getter_prefix = "read_"` / `no_getter_prefix` | Set or clear the builder getter prefix (default is `get_`) |
| `into` / `exact` | Override default `impl Into<T>` behavior across parameters |
| `flag` / `bool_param` | Override `bool` setter mode across parameters |
| `vis = pub(crate)` | Override visibility of generated builder, state module, and methods |
| `crate = path` | Override the `::bok` path used for `bok::state` |

## `#[derive(Partial)]`

Generates a companion partial-overlay struct (`Partial<Name>` by default) where every non-skipped field becomes optional, with zero runtime dependencies and `#![no_std]` support.

### Example

```rust
use std::path::PathBuf;
use bok::Partial;

#[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
pub struct TlsConfig {
    pub allow_insecure: bool,
    pub min_version: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Partial)]
#[bok(partial(derive(Clone, Debug, PartialEq, Eq)))]
pub struct ServiceConfig {
    pub host: String,
    pub port: u16,
    pub ca_bundle: Option<PathBuf>,
    #[bok(partial(nested))]
    pub tls: TlsConfig,
    #[bok(partial(skip))]
    pub runtime_id: u64,
}

let base = ServiceConfig {
    host: String::from("api.example.com"),
    port: 443,
    ca_bundle: None,
    tls: TlsConfig {
        allow_insecure: false,
        min_version: String::from("1.2"),
    },
    runtime_id: 1,
};

let overlay = PartialServiceConfig {
    port: Some(8443),
    tls: Some(PartialTlsConfig {
        min_version: Some(String::from("1.3")),
        ..PartialTlsConfig::default()
    }),
    ..PartialServiceConfig::default()
};

let updated = base.with_partial(overlay);
assert_eq!(updated.port, 8443);
assert_eq!(updated.tls.min_version, "1.3");
```

### Generated items

- Companion struct `Partial<Name>` (or custom `name` / `prefix` / `suffix`) preserving generics, lifetimes, const generics, field docs, `#[cfg(...)]`, and `#[deprecated]`.
- `impl Default` setting every field to `None` (unless `no_default`).
- `is_empty(&self) -> bool` (recursing into `nested` partial fields).
- `apply_to(self, target: &mut Target)` updating every present field in place.
- `merge(&mut self, other: Self)` and `merged(self, other: Self) -> Self` where present fields in `other` win (recursing for `nested` fields).
- `Target::apply_partial(&mut self, partial: Partial<Name>)` and `Target::with_partial(self, partial: Partial<Name>) -> Self`.

### Struct options (`#[bok(partial(...))]`)

| Option | Effect |
|:--|:--|
| `name = "Patch"` | Set an explicit companion struct name (conflicts with `prefix` / `suffix`) |
| `prefix = "My"` / `no_prefix` | Override the default `Partial` prefix |
| `suffix = "Patch"` / `no_suffix` | Append a suffix (for example `no_prefix, suffix = "Patch"` gives `ConfigPatch`) |
| `vis = pub(crate)` | Override companion struct visibility (defaults to target struct visibility) |
| `default` / `no_default` | Emit (default) or omit `impl Default` on the companion struct |
| `wrap_option` / `flatten_option` | Wrap `Option<T>` fields as `Option<Option<T>>` or keep them flat as `Option<T>` (default) |
| `derive(...)` / `no_derive` | Add extra derives to the companion struct or clear crate-configured derives |
| `only(...)` / `only` / `except(...)` | Select which fields appear in the companion struct (pair bare `only` with `#[bok(partial)]` on fields) |
| `attr(...)` | Forward arbitrary attributes (such as `serde(...)`) onto the companion struct |

### Field options (`#[bok(partial(...))]`)

| Option | Effect |
|:--|:--|
| `partial` | Bare marker selecting this field under `#[bok(partial(only))]` |
| `skip` | Omit the field from the companion struct |
| `vis = pub(crate)` | Override field visibility on the companion struct |
| `wrap_option` / `flatten_option` | Override `Option<T>` wrapping for this field |
| `nested` / `nested = CustomPartial` | Project a composite field as `Option<PartialChild>` with recursive `is_empty`, `merge`, and `apply_to` |
| `attr(...)` | Forward arbitrary attributes onto the companion field |
