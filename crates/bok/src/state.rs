//! Compile-time typestate markers for `bok` builders.
//!
//! Each builder field slot uses [`Unset`] or [`Set`].
//! The compiler rejects missing required fields and duplicate setters with no
//! runtime cost.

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

/// Sealed trait implemented by [`Unset`] for unassigned builder field slots.
#[diagnostic::on_unimplemented(
    message = "this builder field has already been set",
    label = "cannot set the same builder field twice unless marked `#[bok(overwritable)]`"
)]
pub trait IsUnset: private::Sealed {}

impl IsUnset for Unset {}

/// Sealed trait implemented by [`Set`] for assigned builder field slots.
#[diagnostic::on_unimplemented(
    message = "a required builder field was not set before calling `build()`",
    label = "set every required field on this builder before building"
)]
pub trait IsSet: private::Sealed {}

impl<T> IsSet for Set<T> {}

/// Sealed trait implemented by both [`Unset`] and [`Set`].
pub trait IsSlot: private::Sealed {}

impl IsSlot for Unset {}
impl<T> IsSlot for Set<T> {}

mod private {
    pub trait Sealed {}

    impl Sealed for super::Unset {}
    impl<T> Sealed for super::Set<T> {}
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "alloc")]
    extern crate alloc;

    use super::{IsSet, IsSlot, IsUnset, Set, Unset};

    const fn assert_unset<S: IsUnset + IsSlot>() {}
    const fn assert_set<S: IsSet + IsSlot>() {}

    #[test]
    fn typestate_markers_format_cleanly_and_satisfy_bounds() {
        assert_unset::<Unset>();
        assert_set::<Set<u32>>();
        assert_eq!(Unset, Unset);
        let set: Set<u32> = Set::default();
        assert_eq!(set, Set::default());
        #[cfg(feature = "alloc")]
        {
            assert_eq!(alloc::format!("{Unset:?}"), "Unset");
            assert_eq!(alloc::format!("{set:?}"), "Set");
        }
    }
}
