//! Shared policy enums and AST specifications across all `bok` derives and
//! crate configuration.

#[cfg(any(feature = "with", feature = "builder"))]
use proc_macro2::Span;
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
use syn::Expr;
#[cfg(any(feature = "with", feature = "builder"))]
use syn::ExprClosure;
#[cfg(any(feature = "with", feature = "builder", feature = "partial"))]
use syn::Type;
#[cfg(feature = "builder")]
use syn::Visibility;

/// Controls whether fields default to `impl Into<T>` or take exact types.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum IntoPolicy {
    /// Smart defaults (`String` and `PathBuf` accept `impl Into<T>`).
    #[default]
    Smart,
    /// Accept `impl Into<T>` for the target field(s).
    Into,
    /// Require the exact field type without `impl Into<T>`.
    Exact,
}

/// Controls whether `bool` fields emit zero-arg toggles or take a `bool`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BoolPolicy {
    /// Emit zero-arg flag toggles (`<flag>()` and `without_<flag>()`).
    #[default]
    Flag,
    /// Emit a single `bool` parameter setter (`<flag>(bool)`).
    Param,
}

/// Whether generated methods, builders, or defaults are `const`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ConstMode {
    /// Standard runtime methods/initializers.
    #[default]
    Runtime,
    /// Compile-time `const` methods/initializers (`#[bok(const)]`).
    Const,
}

impl ConstMode {
    #[cfg(any(feature = "with", feature = "builder"))]
    pub(crate) const fn is_const(self) -> bool {
        matches!(self, Self::Const)
    }
}

/// Controls how getters return a field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GetterReturn {
    /// Smart borrowed views and `Copy` types by value.
    #[default]
    Smart,
    /// Return the field by value (`Copy`).
    Copy,
    /// Return an exact shared reference (`&T`).
    Ref,
    /// Return `&<T as Deref>::Target`.
    Deref,
}

/// Controls whether `#[derive(Getters)]` also emits `<field>_mut(&mut self)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MutPolicy {
    #[default]
    ReadOnly,
    WithMut,
}

/// Controls a method name prefix or suffix.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum PrefixPolicy {
    /// Use the derive's built-in or inherited default affix.
    #[default]
    Default,
    /// Use an explicit non-empty custom affix such as `set_` or `read_`.
    Custom(String),
    /// Emit bare method names with no affix.
    None,
}

impl PrefixPolicy {
    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "partial"
    ))]
    pub(crate) fn resolve<'a>(&'a self, default_affix: &'a str) -> &'a str {
        match self {
            Self::Default => default_affix,
            Self::Custom(affix) => affix.as_str(),
            Self::None => "",
        }
    }

    #[cfg(any(
        feature = "with",
        feature = "getters",
        feature = "builder",
        feature = "partial"
    ))]
    pub(crate) fn layer_over<'a>(&'a self, fallback: &'a Self) -> &'a Self {
        match self {
            Self::Default => fallback,
            Self::Custom(_) | Self::None => self,
        }
    }
}

/// Whether `#[derive(With)]` defaults composite fields to closure setters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NestedDefault {
    /// Value setters unless marked `#[bok(nested)]`.
    #[default]
    Direct,
    /// Closure setters unless marked `#[bok(no_nested)]`.
    Nested,
}

/// Whether `#[derive(Builder)]` emits `to_builder()`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ToBuilderMode {
    /// Emit `to_builder()`.
    #[default]
    Emit,
    /// Omit `to_builder()`.
    Omit,
}

/// Whether builder fields allow repeated assignment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum OverwritePolicy {
    /// Reject setting the same field twice.
    #[default]
    Once,
    /// Allow setting the same field more than once.
    Overwritable,
}

/// Whether builder fields emit getters by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BuilderGetterDefault {
    /// Emit getters only on fields marked `#[bok(getter)]`.
    #[default]
    Disabled,
    /// Emit getters on all fields unless marked `#[bok(no_getter)]`.
    Enabled,
}

/// Whether a derive emits `impl Default` on the target struct.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DefaultImplMode {
    /// Emit `impl Default`.
    Emit,
    /// Omit `impl Default`.
    Omit,
}

/// Whether `#[derive(Defaults)]` allows extra keys in the source file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum UnknownPolicy {
    #[default]
    Deny,
    Allow,
}

/// Whether `#[derive(Defaults)]` `#[bok(inline)]` allows missing fields.
#[cfg(any(feature = "defaults-toml", feature = "defaults-yaml"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InlineMode {
    Strict,
    WithDefault,
}

/// Whether `#[derive(EnumStr)]` parses case-sensitively or case-insensitively.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum MatchMode {
    #[default]
    Sensitive,
    Insensitive,
}

/// Whether `#[derive(EnumStr)]` trims ASCII whitespace before parsing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TrimMode {
    #[default]
    Exact,
    Trim,
}

/// Receiver shape for `EnumStr::as_str`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ReceiverMode {
    #[default]
    Ref,
    Copy,
}

/// Controls optional trait impl emission on `EnumStr`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum EmitToggle {
    #[default]
    Emit,
    Skip,
}

/// Whether a parameter binding is mutable (`mut x`).
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum ParamMut {
    /// Immutable binding (`let x = ...`).
    #[default]
    Immutable,
    /// Mutable binding (`let mut x = ...`).
    Mutable,
}

/// Whether an optional or bool field is forced to be required.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum FieldReqPolicy {
    /// Infer optionality from `Option<T>` or `bool`.
    #[default]
    Infer,
    /// Require the caller to pass the field (`#[bok(required)]`).
    Required,
}

/// Fallback used when a builder or defaults field is omitted.
#[cfg(any(
    feature = "builder",
    feature = "defaults-toml",
    feature = "defaults-yaml"
))]
#[derive(Clone)]
pub(crate) enum DefaultFallback {
    /// Use `Default::default()`.
    TraitDefault,
    /// Run a Rust expr when unset.
    Expr(Box<Expr>),
}

/// Extra derives emitted on a builder via `#[bok(derive(...))]`.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BuilderDerives {
    bits: u8,
}

#[cfg(feature = "builder")]
impl BuilderDerives {
    const CLONE: u8 = 1 << 0;
    const DEBUG: u8 = 1 << 1;
    const PARTIAL_EQ: u8 = 1 << 2;
    const EQ: u8 = 1 << 3;

    pub(crate) const fn has_clone(self) -> bool {
        (self.bits & Self::CLONE) != 0
    }

    pub(crate) const fn has_debug(self) -> bool {
        (self.bits & Self::DEBUG) != 0
    }

    pub(crate) const fn has_partial_eq(self) -> bool {
        (self.bits & Self::PARTIAL_EQ) != 0
    }

    pub(crate) const fn has_eq(self) -> bool {
        (self.bits & Self::EQ) != 0
    }

    pub(crate) fn enable_clone(&mut self) {
        self.bits |= Self::CLONE;
    }

    pub(crate) fn enable_debug(&mut self) {
        self.bits |= Self::DEBUG;
    }

    pub(crate) fn enable_partial_eq(&mut self) {
        self.bits |= Self::PARTIAL_EQ;
    }

    pub(crate) fn enable_eq(&mut self) {
        self.bits |= Self::EQ;
    }

    pub(crate) fn merge(&mut self, other: Self) {
        self.bits |= other.bits;
    }
}

/// Settings for a read-only getter on a builder field.
#[cfg(feature = "builder")]
#[derive(Clone, Default)]
pub(crate) struct BuilderGetterConfig {
    pub(crate) name: Option<String>,
    pub(crate) prefix: PrefixPolicy,
    pub(crate) vis: Option<Visibility>,
    pub(crate) mode: GetterReturn,
}

/// Field-level toggle for builder getters.
#[cfg(feature = "builder")]
#[derive(Clone)]
pub(crate) enum BuilderGetterToggle {
    Enabled(BuilderGetterConfig),
    Disabled,
}

/// Mode for `#[bok(into_future)]` on `async fn` builders.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IntoFutureMode {
    Send,
    Local,
}

/// Parsed spec for one `#[bok(each = "method")]` or `#[bok(each(...))]`
/// accumulator.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) struct EachSpec {
    pub(crate) method: String,
    pub(crate) into_override: Option<IntoPolicy>,
    pub(crate) span: Span,
}

/// Whether `#[derive(bok::Partial)]` wraps existing `Option<T>` fields.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum WrapOptionMode {
    /// Keep `Option<T>` as `Option<T>` (no `Option<Option<T>>`).
    #[default]
    Flatten,
    /// Wrap `Option<T>` into `Option<Option<T>>` to tell absent from `None`.
    Wrap,
}

/// Nested partial mode for a `#[derive(bok::Partial)]` field.
#[cfg(feature = "partial")]
#[derive(Clone)]
pub(crate) enum PartialNestedMode {
    /// Derive the nested partial name from the field type (`Partial<Name>`).
    Auto,
    /// Use an explicit partial type path (`nested = MyPartialChild`).
    Custom(Box<Type>),
}

/// Explicit conversion strategy for a field setter (`try_into`, `from_str`,
/// `clone`, or `map = |...| ...`).
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) enum FieldConv {
    /// Accepts `impl TryInto<T, Error = E>` and returns `Result<..., E>`.
    TryInto,
    /// Accepts `&str`, parses via `FromStr::from_str`, returns `Result<...,
    /// Err>`.
    FromStr,
    /// Accepts `&T` and clones via `Clone::clone`.
    Clone,
    /// Transforms typed closure arguments (infallibly or returning `Result`).
    Map {
        closure: ExprClosure,
        fallible_err: Option<Box<Type>>,
    },
}
