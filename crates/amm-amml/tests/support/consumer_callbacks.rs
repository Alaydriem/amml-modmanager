use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use amm_abi::types::{AmmCallbacks, AmmFrameInput, AmmFrameOutput, AmmStatus, AmmUiEventKind};

// counters of the one consumer a test registers; nextest gives each test its own process
static FRAMES: AtomicU32 = AtomicU32::new(0);
static TEXTURES_LOST: AtomicU32 = AtomicU32::new(0);
// the virtual keys of the key downs a typing consumer got, in order
static KEYS_DOWN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The render-thread callbacks of a consumer mod that draws an empty layer and counts what the manager asks of it.
pub struct ConsumerCallbacks;

impl ConsumerCallbacks {
    pub fn table() -> AmmCallbacks {
        AmmCallbacks {
            size: size_of::<AmmCallbacks>() as u32,
            user: std::ptr::null_mut(),
            frame: Some(Self::frame),
            textures_lost: Some(Self::textures_lost),
        }
    }

    /// The callbacks of a consumer whose layer has a focused text field: every frame reports `wants_keyboard` and
    /// records the key downs it got.
    pub fn typing_table() -> AmmCallbacks {
        AmmCallbacks { frame: Some(Self::typing_frame), ..Self::table() }
    }

    /// How many frames the manager asked the consumer for.
    pub fn frames() -> u32 {
        FRAMES.load(Ordering::SeqCst)
    }

    /// How many times the manager told the consumer its textures are lost.
    pub fn textures_lost_calls() -> u32 {
        TEXTURES_LOST.load(Ordering::SeqCst)
    }

    /// The virtual keys of the key downs a typing consumer got, in order.
    pub fn keys_down() -> Vec<u32> {
        KEYS_DOWN.lock().unwrap().clone()
    }

    unsafe extern "C" fn frame(_user: *mut c_void, _input: *const AmmFrameInput, _out: *mut AmmFrameOutput) -> i32 {
        FRAMES.fetch_add(1, Ordering::SeqCst);
        AmmStatus::Ok as i32
    }

    unsafe extern "C" fn typing_frame(
        _user: *mut c_void,
        input: *const AmmFrameInput,
        out: *mut AmmFrameOutput,
    ) -> i32 {
        FRAMES.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the manager gives a valid input for the call
        let input = unsafe { &*input };
        if !input.events.is_null() {
            // SAFETY: `events` holds `event_count` events for the call
            let events = unsafe { std::slice::from_raw_parts(input.events, input.event_count) };
            let downs = events.iter().filter(|event| event.kind == AmmUiEventKind::Key && event.down);
            KEYS_DOWN.lock().unwrap().extend(downs.map(|event| event.key));
        }
        // SAFETY: the manager gives a valid output for the call
        let out = unsafe { &mut *out };
        out.wants_keyboard = 1;
        out.layer_rect = [0.0, 0.0, input.width as f32, input.height as f32];
        AmmStatus::Ok as i32
    }

    unsafe extern "C" fn textures_lost(_user: *mut c_void) {
        TEXTURES_LOST.fetch_add(1, Ordering::SeqCst);
    }
}
