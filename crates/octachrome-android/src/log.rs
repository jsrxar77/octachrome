//! Lines to Android's log, where `adb logcat -s octachrome` shows them.

use std::ffi::{c_char, c_int, CString};

#[link(name = "log")]
extern "C" {
    fn __android_log_write(prio: c_int, tag: *const c_char, text: *const c_char) -> c_int;
}

const INFO: c_int = 4;

pub fn line(text: &str) {
    let Ok(text) = CString::new(text.replace('\0', " ")) else {
        return;
    };
    // SAFETY: both strings end in a zero and outlive the call.
    unsafe { __android_log_write(INFO, c"octachrome".as_ptr(), text.as_ptr()) };
}
