#[cfg(feature = "alloc")]
extern crate alloc;

#[cfg(feature = "alloc")]
use alloc::string::String;
#[cfg(feature = "alloc")]
use core::fmt;

#[cfg(feature = "alloc")]
use rstest::rstest;

use super::{
    AssignedSlot, CanAssign, FieldSlot, IsSet, IsSlot, IsUnset, PreSet, Set, Unset,
    const_forget_unset, const_unwrap,
};

const fn assert_unset<S: IsUnset + CanAssign + FieldSlot + IsSlot>() {}
const fn assert_preset<S: AssignedSlot + CanAssign + IsSet + FieldSlot + IsSlot>() {}
const fn assert_set<S: AssignedSlot + IsSet + FieldSlot + IsSlot>() {}
const fn assert_send_sync_copy<T: Send + Sync + Copy + Unpin>() {}

#[cfg(feature = "alloc")]
fn render_slot<S: FieldSlot, T>(storage: &S::Storage<T>) -> String {
    alloc::format!("{:?}", fmt::from_fn(|f| S::fmt_slot::<T>(storage, f)))
}

#[cfg(feature = "alloc")]
fn render_slot_debug<S: FieldSlot, T: fmt::Debug>(storage: &S::Storage<T>) -> String {
    alloc::format!("{:?}", fmt::from_fn(|f| S::fmt_slot_debug::<T>(storage, f)))
}

#[test]
fn typestate_markers_satisfy_bounds_and_slot_conversions() {
    const UNWRAPPED: u16 = const_unwrap(Some(8080));

    assert_unset::<Unset>();
    assert_preset::<PreSet<u32>>();
    assert_set::<Set<u32>>();
    assert_send_sync_copy::<Unset>();
    assert_send_sync_copy::<Set<u32>>();
    assert_send_sync_copy::<PreSet<u32>>();
    assert_eq!(Unset, Unset);
    assert_eq!(Set::<u32>::default(), Set::<u32>::default());
    assert_eq!(PreSet::<u32>::default(), PreSet::<u32>::default());
    assert_eq!(Unset::into_option::<u32>(()), None);
    assert_eq!(Unset::as_option::<u32>(&()), None);
    assert_eq!(<Set<u32> as AssignedSlot>::into_value(42_u32), 42);
    assert_eq!(<Set<u32> as AssignedSlot>::as_value(&42_u32), &42);
    assert_eq!(Set::<u32>::into_option(42_u32), Some(42));
    assert_eq!(Set::<u32>::as_option(&42_u32), Some(&42));
    assert_eq!(<PreSet<u32> as AssignedSlot>::into_value(7_u32), 7);
    assert_eq!(<PreSet<u32> as AssignedSlot>::as_value(&7_u32), &7);
    assert_eq!(PreSet::<u32>::into_option(7_u32), Some(7));
    assert_eq!(PreSet::<u32>::as_option(&7_u32), Some(&7));
    assert_eq!(UNWRAPPED, 8080);
    const_forget_unset::<u16>(None);
}

#[cfg(feature = "alloc")]
#[rstest]
#[case::unset_marker(alloc::format!("{:?}", Unset), "Unset")]
#[case::set_marker(alloc::format!("{:?}", Set::<u32>::default()), "Set")]
#[case::preset_marker(alloc::format!("{:?}", PreSet::<u32>::default()), "PreSet")]
#[case::unset_slot(render_slot::<Unset, u32>(&()), "<unset>")]
#[case::set_slot(render_slot::<Set<u32>, u32>(&9_u32), "<set>")]
#[case::preset_slot(render_slot::<PreSet<u32>, u32>(&9_u32), "<preset>")]
#[case::unset_debug(render_slot_debug::<Unset, u32>(&()), "<unset>")]
#[case::set_debug(render_slot_debug::<Set<u32>, u32>(&9_u32), "9")]
#[case::preset_debug(render_slot_debug::<PreSet<u32>, u32>(&7_u32), "7")]
fn formats_slot_markers_and_slot_labels(#[case] actual: String, #[case] expected: &str) {
    assert_eq!(actual, expected);
}
