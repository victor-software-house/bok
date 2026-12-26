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
    message = "this builder field has already been set",
    label = "cannot set the same builder field twice unless marked `#[bok(overwritable)]`"
)]
pub trait IsUnset: private::Sealed {}

impl IsUnset for Unset {}

/// Sealed marker trait implemented by [`Set`] and [`PreSet`] for set slots.
#[diagnostic::on_unimplemented(
    message = "a required builder field was not set before calling `build()`",
    label = "set every required field on this builder before building"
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
/// Setters require `CanAssign` unless marked `#[bok(overwritable)]`.
#[diagnostic::on_unimplemented(
    message = "this builder field has already been set",
    label = "cannot set the same builder field twice unless marked `#[bok(overwritable)]`"
)]
pub trait CanAssign: FieldSlot {}

impl CanAssign for Unset {}
impl<T> CanAssign for PreSet<T> {}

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
#[diagnostic::on_unimplemented(
    message = "a required builder field was not set before calling `build()`",
    label = "set every required field on this builder before building"
)]
pub trait AssignedSlot: FieldSlot + IsSet {
    /// Extracts the stored field value without runtime branching.
    fn into_value<T>(storage: Self::Storage<T>) -> T;
}

impl<M> AssignedSlot for Set<M> {
    #[inline]
    fn into_value<T>(storage: T) -> T {
        storage
    }
}

impl<M> AssignedSlot for PreSet<M> {
    #[inline]
    fn into_value<T>(storage: T) -> T {
        storage
    }
}

/// `Debug` adapter used by generated builders to format any field slot without
/// adding `T: Debug` bounds.
pub struct SlotDebug<'a, S: FieldSlot, T>(&'a S::Storage<T>);

impl<'a, S: FieldSlot, T> SlotDebug<'a, S, T> {
    /// Wraps a reference to a builder slot for `fmt::DebugStruct::field`.
    #[must_use]
    pub const fn new(storage: &'a S::Storage<T>) -> Self {
        Self(storage)
    }
}

impl<S: FieldSlot, T> fmt::Debug for SlotDebug<'_, S, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        S::fmt_slot::<T>(self.0, f)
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
