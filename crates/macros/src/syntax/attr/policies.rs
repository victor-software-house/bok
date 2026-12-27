//! Policy enums and option specs for `#[bok(...)]`.

#[cfg(any(feature = "with", feature = "builder"))]
use proc_macro2::Span;
#[cfg(feature = "builder")]
use syn::Visibility;
#[cfg(any(feature = "with", feature = "builder"))]
use syn::{ExprClosure, Type};

#[cfg(feature = "builder")]
use super::GetterReturn;

/// Whether `bool` flag fields emit a `set_<flag>(bool)` method.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BoolSetterPolicy {
    /// Emit `set_<flag>(bool)` alongside `<flag>()` and `no_<flag>()`.
    #[default]
    Emit,
    /// Omit the runtime `set_<flag>(bool)` method.
    Omit,
}

/// Whether generated methods and builder steps are `const fn`.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ConstMode {
    /// Standard runtime methods.
    #[default]
    Runtime,
    /// Const methods (`#[bok(const)]` / `#[bok(const_fn)]`).
    Const,
}

#[cfg(any(feature = "with", feature = "builder"))]
impl ConstMode {
    pub(crate) const fn is_const(self) -> bool {
        matches!(self, Self::Const)
    }
}

/// Whether `#[derive(With)]` defaults fields to closure setters.
#[cfg(feature = "with")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum NestedDefault {
    /// Value setters unless marked `#[bok(nested)]`.
    #[default]
    Direct,
    /// Closure setters unless marked `#[bok(no_nested)]`.
    Nested,
}

/// Whether `#[derive(Builder)]` emits `to_builder()`.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ToBuilderMode {
    /// Emit `to_builder()`.
    #[default]
    Emit,
    /// Omit `to_builder()`.
    Omit,
}

/// Whether builder fields allow repeated assignment.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum OverwritePolicy {
    /// Reject setting the same field twice.
    #[default]
    Once,
    /// Allow setting the same field more than once.
    Overwritable,
}

/// Whether builder fields emit getters by default.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum BuilderGetterDefault {
    /// Emit getters only on fields marked `#[bok(getter)]`.
    #[default]
    Disabled,
    /// Emit getters on all fields unless marked `#[bok(no_getter)]`.
    Enabled,
}

/// Whether `#[derive(Builder)]` emits `impl Default`.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum DefaultImplMode {
    /// Do not emit `impl Default`.
    #[default]
    None,
    /// Emit `impl Default` forwarding to `Self::builder().build()`.
    DeriveFromBuilder,
}

/// Whether a parameter binding is mutable (`mut x`).
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ParamMut {
    /// Immutable binding (`let x = ...`).
    #[default]
    Immutable,
    /// Mutable binding (`let mut x = ...`).
    Mutable,
}

/// Whether an optional or bool field is forced to be required.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum FieldReqPolicy {
    /// Infer optionality from `Option<T>` or `bool`.
    #[default]
    Infer,
    /// Require the caller to pass the field (`#[bok(required)]`).
    Required,
}

/// Extra derives emitted on a builder via `#[bok(derive(...))]`.
#[cfg(feature = "builder")]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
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
}

/// Settings for a read-only getter on a builder field.
#[cfg(feature = "builder")]
#[derive(Clone, Default)]
pub(crate) struct BuilderGetterConfig {
    pub(crate) name: Option<String>,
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
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum IntoFutureMode {
    Send,
    Local,
}

/// Verb for one push or insert method.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccumOp {
    Push,
    Insert,
}

/// Conversion mode for push or insert arguments.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum AccumConv {
    Exact,
    Into,
}

/// Parsed spec for `push`, `push_into`, `insert`, or `insert_into`.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) struct PushSpec {
    pub(crate) op: AccumOp,
    pub(crate) method: String,
    pub(crate) conv: AccumConv,
    pub(crate) span: Span,
}

/// Built-in path targets for `#[bok(with = path)]`.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum WithPathTarget {
    FromIterator,
    From,
    TryFrom,
    FromStr,
    Clone,
}

/// Target of `#[bok(with = ...)]` on `With` or `Builder`.
#[cfg(any(feature = "with", feature = "builder"))]
#[derive(Clone)]
pub(crate) enum CustomWithTarget {
    Closure {
        closure: ExprClosure,
        fallible_err: Option<Box<Type>>,
    },
    WellKnownPath {
        target: WithPathTarget,
        span: Span,
    },
}
