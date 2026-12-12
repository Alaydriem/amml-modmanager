use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use amm_abi::types::{AmmHubReply, AmmStatus};
use amm_core::errors::HubError;
use amm_core::structs::hub::CallbackId;
use amm_ffi::services::{HubCallbackEntry, HubCallbacks};

unsafe extern "C" fn handler(_: *const c_void, _: *const u8, _: usize, _: *mut AmmHubReply) -> AmmStatus {
    AmmStatus::Ok
}

unsafe extern "C" fn noop(_: *const c_void) {}

fn entry(user_data: usize) -> HubCallbackEntry {
    HubCallbackEntry { callback: handler, user_data, retain: noop, release: noop }
}

#[test]
fn insert_past_capacity_is_refused_and_keeps_the_entries() {
    let mut callbacks = HubCallbacks::new(2);
    callbacks.insert(CallbackId(1), entry(1)).expect("room");
    callbacks.insert(CallbackId(2), entry(2)).expect("room");

    let third = callbacks.insert(CallbackId(3), entry(3));

    assert_eq!(third, Err(HubError::Full));
    assert_eq!(callbacks.len(), 2);
    assert!(callbacks.get(CallbackId(1)).is_some());
    assert!(callbacks.get(CallbackId(3)).is_none());
}

#[test]
fn take_all_removes_only_the_named_entries_in_order() {
    let mut callbacks = HubCallbacks::new(4);
    for n in 1..=3 {
        callbacks.insert(CallbackId(n), entry(n as usize)).expect("room");
    }

    let taken = callbacks.take_all(&[CallbackId(3), CallbackId(9), CallbackId(1)]);

    assert_eq!(taken.iter().map(|taken| taken.user_data).collect::<Vec<_>>(), vec![3, 1]);
    assert_eq!(callbacks.len(), 1);
    assert!(callbacks.get(CallbackId(2)).is_some());
}

static RELEASED: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" fn count_release(data: *const c_void) {
    RELEASED.fetch_add(data as usize, Ordering::SeqCst);
}

#[test]
fn release_all_releases_each_remaining_registration_once() {
    let mut callbacks = HubCallbacks::new(4);
    for n in [1usize, 10, 100] {
        let counted = HubCallbackEntry { callback: handler, user_data: n, retain: noop, release: count_release };
        callbacks.insert(CallbackId(n as u64), counted).expect("room");
    }
    callbacks.take_all(&[CallbackId(100)]);

    let released = callbacks.release_all();
    let again = callbacks.release_all();

    assert_eq!(released, 2);
    assert_eq!(again, 0);
    assert_eq!(RELEASED.load(Ordering::SeqCst), 11);
    assert!(callbacks.is_empty());
}

#[test]
fn get_does_not_remove() {
    let mut callbacks = HubCallbacks::new(1);
    callbacks.insert(CallbackId(1), entry(7)).expect("room");

    assert_eq!(callbacks.get(CallbackId(1)).map(|found| found.user_data), Some(7));
    assert_eq!(callbacks.get(CallbackId(1)).map(|found| found.user_data), Some(7));
}
