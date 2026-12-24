//! Octachrome on Android. The app (`android/`) asks for the USB permission, opens the MK3 and
//! hands its file descriptor over; everything else (screens, LEDs, pads, sound) happens here.
#![cfg(target_os = "android")]

mod cpu;
mod log;
mod midi;
mod panel;
mod session;
mod sound;

use jni::{
    objects::{JClass, JString},
    sys::{jint, jstring},
    JNIEnv,
};
use session::{Connections, Session};
use std::{
    os::fd::BorrowedFd,
    sync::{Mutex, MutexGuard},
};

static SESSION: Mutex<Option<Session>> = Mutex::new(None);

fn session() -> MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(|e| e.into_inner())
}

/// Play on the MK3 behind `fd` and `audio`, two connections of `UsbManager.openDevice`: the sound needs one of
/// its own. The descriptors are duplicated: the app closes its own. `dir` is the app's private folder, for the settings.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_start(
    mut env: JNIEnv,
    _: JClass,
    fd: jint,
    audio: jint,
    dir: JString,
) {
    let mut current = session();
    let dir: String = env.get_string(&dir).map(Into::into).unwrap_or_default();
    // SAFETY: the app keeps its connections open during this call.
    let own = |fd| unsafe { BorrowedFd::borrow_raw(fd) }.try_clone_to_owned();
    let mk3 = || Connections {
        controls: own(fd),
        audio: own(audio),
    };
    // The MK3 came back to what was being played, or it is the first time.
    if !current.as_ref().is_some_and(|s| s.attach(mk3())) {
        drop(current.take());
        *current = Some(Session::start(mk3(), dir));
    }
}

/// Let go of the MK3, unplugged or not, and keep what is being played for when it is back. Returns when it is done.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_release(_: JNIEnv, _: JClass) {
    if let Some(s) = session().as_ref() {
        s.release();
    }
}

/// End: leave the MK3 dark, let go of it and forget what was being played. Returns when it is done.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_stop(_: JNIEnv, _: JClass) {
    drop(session().take());
}

/// 0 stopped, 1 opening, 2 playing, 3 failed (see `detail`), 4 waiting for the MK3.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_state(_: JNIEnv, _: JClass) -> jint {
    session().as_ref().map_or(0, |s| s.state() as jint)
}

/// What is being played, for the app's screen (see `panel.rs`). Only worked out while someone asks for it.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_status(env: JNIEnv, _: JClass) -> jstring {
    let text = session().as_ref().map(Session::status).unwrap_or_default();
    env.new_string(text)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}

/// One line for whoever has to find out what happens: the error, or the measurements.
#[no_mangle]
pub extern "system" fn Java_app_octachrome_Native_detail(env: JNIEnv, _: JClass) -> jstring {
    let text = session().as_ref().map(Session::detail).unwrap_or_default();
    env.new_string(text)
        .map_or(std::ptr::null_mut(), |s| s.into_raw())
}
