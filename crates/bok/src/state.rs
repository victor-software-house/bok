//! Compile-time typestate markers and zero-overhead slot storage for `bok`
//! builders.
//!
//! Each builder field slot uses [`Unset`], [`PreSet`], or [`Set`].
//! Unset slots store `()` (zero bytes) and set slots store `T` directly, so
//! generated `build()` methods require no `Option::unwrap` or `unsafe`.

use core::fmt::{self, Debug};
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::mem;

/// Marker type for a builder field that has not been assigned yet.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Unset;

impl Debug for Unset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Unset")
    }
}

/// Marker type for a builder field that has been assigned.
pub struct Set<T: ?Sized>(PhantomData<fn() -> T>);

impl<T: ?Sized> Clone for Set<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for Set<T> {}

impl<T: ?Sized> Default for Set<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: ?Sized> PartialEq for Set<T> {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl<T: ?Sized> Eq for Set<T> {}

impl<T: ?Sized> Hash for Set<T> {
    fn hash<H: Hasher>(&self, _state: &mut H) {}
}

impl<T: ?Sized> Debug for Set<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Set")
    }
}

/// Marker type for a builder field pre-populated by `to_builder()`.
///
/// Implements both [`AssignedSlot`] (so `build()` works immediately) and
/// [`CanAssign`] (so callers may override the field once before transitioning
/// to [`Set`]).
pub struct PreSet<T: ?Sized>(PhantomData<fn() -> T>);

impl<T: ?Sized> Clone for PreSet<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: ?Sized> Copy for PreSet<T> {}

impl<T: ?Sized> Default for PreSet<T> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

impl<T: ?Sized> PartialEq for PreSet<T> {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl<T: ?Sized> Eq for PreSet<T> {}

impl<T: ?Sized> Hash for PreSet<T> {
    fn hash<H: Hasher>(&self, _state: &mut H) {}
}

impl<T: ?Sized> Debug for PreSet<T> {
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

#[diagnostic::do_not_recommend]
impl IsUnset for Unset {}

/// Sealed marker trait implemented by [`Set`] and [`PreSet`] for set slots.
#[diagnostic::on_unimplemented(
    message = "required builder field was not set",
    label = "set every required field before finishing this builder"
)]
pub trait IsSet: private::Sealed {}

#[diagnostic::do_not_recommend]
impl<T: ?Sized> IsSet for Set<T> {}
#[diagnostic::do_not_recommend]
impl<T: ?Sized> IsSet for PreSet<T> {}

/// Sealed marker trait implemented by [`Unset`], [`PreSet`], and [`Set`].
pub trait IsSlot: private::Sealed {}

impl IsSlot for Unset {}
impl<T: ?Sized> IsSlot for Set<T> {}
impl<T: ?Sized> IsSlot for PreSet<T> {}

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
pub trait CanAssign<Field: ?Sized = ()>: FieldSlot {}

#[diagnostic::do_not_recommend]
impl<Field: ?Sized> CanAssign<Field> for Unset {}
#[diagnostic::do_not_recommend]
impl<T: ?Sized, Field: ?Sized> CanAssign<Field> for PreSet<T> {}

/// Sealed storage trait implemented by [`Unset`], [`PreSet`], and [`Set`].
pub trait FieldSlot: IsSlot {
    /// Backing storage for a field of type `T` in this slot state.
    type Storage<T>;

    /// Converts the slot storage into an `Option<T>`.
    fn into_option<T>(storage: Self::Storage<T>) -> Option<T>;

    /// Borrows the slot storage as an `Option<&T>`.
    fn as_option<T>(storage: &Self::Storage<T>) -> Option<&T>;

    /// Formats the slot presence for `Debug` without requiring `T: Debug`.
    ///
    /// # Errors
    ///
    /// Propagates formatting errors from `f`.
    fn fmt_slot<T>(storage: &Self::Storage<T>, f: &mut fmt::Formatter<'_>) -> fmt::Result;

    /// Formats the stored value using `Debug`, or `<unset>` when empty.
    ///
    /// # Errors
    ///
    /// Propagates formatting errors from `f`.
    fn fmt_slot_debug<T: Debug>(
        storage: &Self::Storage<T>,
        f: &mut fmt::Formatter<'_>,
    ) -> fmt::Result;
}

impl FieldSlot for Unset {
    type Storage<T> = ();

    #[inline]
    fn into_option<T>((): ()) -> Option<T> {
        None
    }

    #[inline]
    fn as_option<T>((): &()) -> Option<&T> {
        None
    }

    fn fmt_slot<T>((): &(), f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<unset>")
    }

    fn fmt_slot_debug<T: Debug>((): &(), f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<unset>")
    }
}

impl<M: ?Sized> FieldSlot for Set<M> {
    type Storage<T> = T;

    #[inline]
    fn into_option<T>(storage: T) -> Option<T> {
        Some(storage)
    }

    #[inline]
    fn as_option<T>(storage: &T) -> Option<&T> {
        Some(storage)
    }

    fn fmt_slot<T>(_storage: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<set>")
    }

    fn fmt_slot_debug<T: Debug>(storage: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(storage, f)
    }
}

impl<M: ?Sized> FieldSlot for PreSet<M> {
    type Storage<T> = T;

    #[inline]
    fn into_option<T>(storage: T) -> Option<T> {
        Some(storage)
    }

    #[inline]
    fn as_option<T>(storage: &T) -> Option<&T> {
        Some(storage)
    }

    fn fmt_slot<T>(_storage: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<preset>")
    }

    fn fmt_slot_debug<T: Debug>(storage: &T, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(storage, f)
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
pub trait AssignedSlot<Field: ?Sized = ()>: FieldSlot + IsSet {
    /// Extracts the stored field value without runtime branching.
    fn into_value<T>(storage: Self::Storage<T>) -> T;

    /// Borrows the stored field value without runtime branching.
    fn as_value<T>(storage: &Self::Storage<T>) -> &T;
}

#[diagnostic::do_not_recommend]
impl<M: ?Sized, Field: ?Sized> AssignedSlot<Field> for Set<M> {
    #[inline]
    fn into_value<T>(storage: T) -> T {
        storage
    }

    #[inline]
    fn as_value<T>(storage: &T) -> &T {
        storage
    }
}

#[diagnostic::do_not_recommend]
impl<M: ?Sized, Field: ?Sized> AssignedSlot<Field> for PreSet<M> {
    #[inline]
    fn into_value<T>(storage: T) -> T {
        storage
    }

    #[inline]
    fn as_value<T>(storage: &T) -> &T {
        storage
    }
}

/// Unwraps a populated slot inside a `#[bok(const)]` builder.
#[doc(hidden)]
#[inline]
#[expect(
    clippy::unwrap_used,
    reason = "const typestate AssignedSlot bound proves the slot is Some"
)]
pub const fn const_unwrap<T>(value: Option<T>) -> T {
    Option::unwrap(value)
}

/// Discards an unset `Option<T>` slot in `const fn` without needing `T: Copy`.
#[doc(hidden)]
#[inline]
#[expect(
    clippy::mem_forget,
    reason = "const typestate CanAssign proves an unset slot is None; forgetting None leaks nothing"
)]
pub const fn const_forget_unset<T>(slot: Option<T>) {
    let is_some = slot.is_some();
    mem::forget(slot);
    assert!(!is_some, "bok: typestate CanAssign invariant violated");
}

mod private {
    pub trait Sealed {}

    impl Sealed for super::Unset {}
    impl<T: ?Sized> Sealed for super::Set<T> {}
    impl<T: ?Sized> Sealed for super::PreSet<T> {}
}

#[cfg(test)]
mod tests;
