package app.octachrome

/** Octachrome itself, in Rust: crates/octachrome-android. */
object Native {
    init { System.loadLibrary("octachrome_android") }

    const val STOPPED = 0
    const val OPENING = 1
    const val PLAYING = 2
    const val FAILED = 3
    const val WAITING = 4

    /** Play on the MK3 behind [fd] and [audio], two connections that stay the caller's to close. [dir] holds the settings. */
    @JvmStatic external fun start(fd: Int, audio: Int, dir: String)

    /** Let go of the MK3 and keep what is being played: [start] goes on with it. */
    @JvmStatic external fun release()

    /** The end: what was being played is forgotten. */
    @JvmStatic external fun stop()
    @JvmStatic external fun state(): Int
    @JvmStatic external fun detail(): String?

    /** What is being played, for the screen: lines of `key=value` (crates/octachrome-android/src/panel.rs). */
    @JvmStatic external fun status(): String?
}
