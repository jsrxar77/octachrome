//! Octachrome on Android. The app (`android/`) asks for the USB permission, opens the MK3 and
//! hands its file descriptor over; everything else (screens, LEDs, pads) happens here.
//!
//! No sound yet (docs/roadmap.md, phase 13, step 4): a thread runs the engine at its real pace and
//! throws the audio away, because the sequencer's clock lives in `Engine::render`.
#![cfg(target_os = "android")]

mod log;
mod session;

use jni::{
    objects::{JClass, JString},
    sys::{jint, jstring},
    JNIEnv,
};
use session::Session;
use std::{
    os::fd::BorrowedFd,
    sync::{Mutex, MutexGuard},
};

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

/// Play on the MK3 behind `fd`, a connection of `UsbManager.openDevice`. The descriptor is
/// duplicated: the app closes its own. `dir` is the app's private folder, for the settings.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_start(mut env: JNIEnv, _: JClass, fd: jint, dir: JString) {
    let mut current = session();
    // The old session lets go of the interfaces before the new one claims them.
    drop(current.take());
    let dir: String = env.get_string(&dir).map(Into::into).unwrap_or_default();
    // SAFETY: the app keeps its connection open during this call.
    let own = unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned();
    *current = Some(Session::start(own, dir));
}

/// Leave the MK3 dark and let go of it. Returns when it is done.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_stop(_: JNIEnv, _: JClass) {
    drop(session().take());
}

/// 0 stopped, 1 opening, 2 playing, 3 failed (see `detail`).
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_state(_: JNIEnv, _: JClass) -> jint {
    session().as_ref().map_or(0, |s| s.state() as jint)
}

/// One line for whoever has to find out what happens: the error, or the measurements.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_detail(env: JNIEnv, _: JClass) -> jstring {
    let text = session().as_ref().map(Session::detail).unwrap_or_default();
    env.new_string(text).map_or(std::ptr::null_mut(), |s| s.into_raw())
}
