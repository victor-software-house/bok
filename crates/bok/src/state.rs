//! Compile-time typestate markers and zero-overhead slot storage for `bok`
//! builders.
//!
//! Each builder field slot uses [`Unset`], [`PreSet`], or [`Set`].
//! Unset slots store `()` (zero bytes) and set slots store `T` directly, so
//! generated `build()` methods require no `Option::unwrap` or `unsafe`.

use core::fmt;
use core::marker::PhantomData;

/// Marker type for a builder field that has not been assigned yet.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Unset;

impl fmt::Debug for Unset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Unset")
    }
}

/// Marker type for a builder field that has been assigned.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Set<T>(PhantomData<fn() -> T>);

impl<T> fmt::Debug for Set<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Set")
    }
}

/// Marker type for a builder field pre-populated by `to_builder()`.
///
/// Implements both [`AssignedSlot`] (so `build()` works immediately) and
/// [`CanAssign`] (so callers may override the field once before transitioning
/// to [`Set`]).
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PreSet<T>(PhantomData<fn() -> T>);

impl<T> fmt::Debug for PreSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PreSet")
    }
}

/// Sealed marker trait implemented by [`Unset`] for unassigned field slots.
#[diagnostic::on_unimplemented(
    message = "builder field was already set",
    label = "cannot set the same builder field twice unless marked `#[bok(overwritable)]`"
)]
pub trait IsUnset: private::Sealed {}

impl IsUnset for Unset {}

/// Sealed marker trait implemented by [`Set`] and [`PreSet`] for set slots.
#[diagnostic::on_unimplemented(
    message = "required builder field was not set",
    label = "set every required field before finishing this builder"
)]
pub trait IsSet: private::Sealed {}

impl<T> IsSet for Set<T> {}
impl<T> IsSet for PreSet<T> {}

/// Sealed marker trait implemented by [`Unset`], [`PreSet`], and [`Set`].
pub trait IsSlot: private::Sealed {}

impl IsSlot for Unset {}
impl<T> IsSlot for Set<T> {}
impl<T> IsSlot for PreSet<T> {}

/// Sealed trait implemented by [`Unset`] and [`PreSet`] for assignable slots.
///
/// Setters require `CanAssign` unless marked `#[bok(overwritable)]`:
///
/// ```compile_fail,E0277
/// use bok::Builder;
///
/// #[derive(Builder)]
/// struct Endpoint {
///     port: u16,
/// }
///
/// let _endpoint = Endpoint::builder().port(80).port(443).build();
/// ```
#[diagnostic::on_unimplemented(
    message = "builder field `{Field}` was already set",
    label = "cannot set `{Field}` twice unless marked `#[bok(overwritable)]`"
)]
pub trait CanAssign<Field = ()>: FieldSlot {}

impl<Field> CanAssign<Field> for Unset {}
impl<T, Field> CanAssign<Field> for PreSet<T> {}

/// Sealed storage trait implemented by [`Unset`], [`PreSet`], and [`Set`].
pub trait FieldSlot: IsSlot {
    /// Backing storage for a field of type `T` in this slot state.
    type Storage<T>;

    /// Converts the slot storage into an `Option<T>`.
    fn into_option<T>(storage: Self::Storage<T>) -> Option<T>;

    /// Formats the slot presence for `Debug` without requiring `T: Debug`.
    ///
    /// # Errors
    ///
    /// Propagates formatting errors from `f`.
    fn fmt_slot<T>(storage: &Self::Storage<T>, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

impl FieldSlot for Unset {
    type Storage<T> = ();

    #[inline]
    fn into_option<T>((): ()) -> Option<T> {
        None
    }

    fn fmt_slot<T>((): &(), f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<unset>")
    }
}

impl<M> FieldSlot for Set<M> {
    type Storage<T> = T;

    #[inline]
    fn into_option<T>(storage: T) -> Option<T> {
        Some(storage)
    }

    fn fmt_slot<T>(_storage: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<set>")
    }
}

impl<M> FieldSlot for PreSet<M> {
    type Storage<T> = T;

    #[inline]
    fn into_option<T>(storage: T) -> Option<T> {
        Some(storage)
    }

    fn fmt_slot<T>(_storage: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<preset>")
    }
}

/// Sealed trait implemented by [`Set`] and [`PreSet`] for populated slots.
///
/// Missing required fields fail to compile when finishing a builder:
///
/// ```compile_fail,E0277
/// use bok::Builder;
///
/// #[derive(Builder)]
/// struct Endpoint {
///     host: &'static str,
///     port: u16,
/// }
///
/// let _endpoint = Endpoint::builder().host("api.example.com").build();
/// ```
#[diagnostic::on_unimplemented(
    message = "required builder field `{Field}` was not set",
    label = "set `{Field}` before finishing this builder"
)]
pub trait AssignedSlot<Field = ()>: FieldSlot + IsSet {
    /// Extracts the stored field value without runtime branching.
    fn into_value<T>(storage: Self::Storage<T>) -> T;
}

impl<M, Field> AssignedSlot<Field> for Set<M> {
    #[inline]
    fn into_value<T>(storage: T) -> T {
        storage
    }
}

impl<M, Field> AssignedSlot<Field> for PreSet<M> {
    #[inline]
    fn into_value<T>(storage: T) -> T {
        storage
    }
}

mod private {
    pub trait Sealed {}

    impl Sealed for super::Unset {}
    impl<T> Sealed for super::Set<T> {}
    impl<T> Sealed for super::PreSet<T> {}
}

#[cfg(test)]
mod tests;
