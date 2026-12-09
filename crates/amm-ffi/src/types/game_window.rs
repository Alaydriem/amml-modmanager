use std::num::NonZeroIsize;
use std::path::PathBuf;

use amm_ui::model::ImagePick;
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawWindowHandle, Win32WindowHandle, WindowHandle,
};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

/// The game window as the owner of the manager's file dialog. `amml-api` gives no window handle, so it is the
/// foreground window at the moment of a click in the panel, taken only when this process owns it.
pub struct GameWindow {
    handle: NonZeroIsize,
}

impl GameWindow {
    /// The window `handle` when its process `window_process` is `own_process`; `None` for a handle of 0 or a
    /// window of another process.
    pub fn of_process(handle: isize, window_process: u32, own_process: u32) -> Option<Self> {
        if window_process != own_process {
            return None;
        }
        NonZeroIsize::new(handle).map(|handle| Self { handle })
    }

    /// The foreground window when this process owns it.
    pub fn foreground() -> Option<Self> {
        let mut window_process = 0u32;
        // SAFETY: the three calls only read the window manager's and the process's state; `window_process` is a live
        // local for the call, and a foreground handle of null gives a process id of 0
        let (handle, own_process) = unsafe {
            let window = GetForegroundWindow();
            GetWindowThreadProcessId(window, &raw mut window_process);
            (window as isize, GetCurrentProcessId())
        };
        Self::of_process(handle, window_process, own_process)
    }

    /// The image setting's file dialog, owned by the game window when it is in front, so it opens over the game.
    /// It runs on the image pick's own thread.
    pub fn pick_image() -> Option<PathBuf> {
        match Self::foreground() {
            Some(owner) => ImagePick::owned_dialog(&owner),
            None => ImagePick::dialog(),
        }
    }
}

impl HasWindowHandle for GameWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let raw = RawWindowHandle::Win32(Win32WindowHandle::new(self.handle));
        // SAFETY: the handle names a top-level window of this process. Windows checks every handle it is given, so
        // a window closed while the dialog is open makes the dialog's calls on it fail; nothing reads freed memory
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}

impl HasDisplayHandle for GameWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        Ok(DisplayHandle::windows())
    }
}
