use amm_ffi::types::GameWindow;

const OWN_PROCESS: u32 = 4100;

#[test]
fn a_window_of_this_process_is_the_owner() {
    assert!(GameWindow::of_process(0x230E4E, OWN_PROCESS, OWN_PROCESS).is_some());
}

#[test]
fn a_window_of_another_process_is_never_the_owner() {
    assert!(GameWindow::of_process(0x230E4E, OWN_PROCESS + 1, OWN_PROCESS).is_none());
}

#[test]
fn no_foreground_window_gives_no_owner() {
    assert!(GameWindow::of_process(0, OWN_PROCESS, OWN_PROCESS).is_none());
}

#[test]
fn the_test_process_has_no_window_to_own_the_dialog() {
    // the test process opens no window, so the foreground window, if any, belongs to another process
    assert!(GameWindow::foreground().is_none());
}
