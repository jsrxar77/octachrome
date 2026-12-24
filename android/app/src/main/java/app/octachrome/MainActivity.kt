package app.octachrome

import android.Manifest
import android.app.Activity
import android.app.AlertDialog
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.BatteryManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.view.WindowManager

/**
 * Everything is played and seen on the MK3. This screen only says how it is going ([Panel]): it asks for the
 * permission and starts [PlayService], which goes on without it.
 */
class MainActivity : Activity() {
    private val usb by lazy { getSystemService(UsbManager::class.java) }
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var panel: Panel

    /** The one the player said no to (it is not asked again until it is replugged). */
    private var asked: UsbDevice? = null
    private var message = R.string.plug

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val device = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
            when (intent.action) {
                PERMISSION -> connect()
                UsbManager.ACTION_USB_DEVICE_DETACHED -> if (device?.isMk3() == true) {
                    asked = null
                    message = R.string.plug
                }
            }
        }
    }

    /** Only while the screen is on and the app is on it. */
    private val refresh = object : Runnable {
        override fun run() {
            val state = Native.state()
            val status = Status(Native.status())
            val sounding = state == Native.PLAYING && status.playing
            val (title, hint) = when (state) {
                Native.OPENING -> R.string.opening_short to R.string.plug_hint
                Native.PLAYING -> (if (sounding) R.string.sounding else R.string.ready) to R.string.ready_hint
                Native.FAILED -> R.string.failed_short to R.string.failed_hint
                Native.WAITING -> R.string.waiting_short to if (asking()) message else R.string.waiting_hint
                else -> R.string.plug_short to if (message == R.string.plug) R.string.plug_hint else message
            }
            val about = if (state == Native.PLAYING) getString(R.string.connected, duration()) else getString(hint)
            val plugged = usb.deviceList.values.any { it.isMk3() }
            panel.show(getString(title), about, status, sounding, facts(status), Native.detail().orEmpty(), plugged)
            handler.postDelayed(this, if (sounding) 66 else 500)
        }
    }

    private fun asking() = message == R.string.allow || message == R.string.denied

    /** What is said under the tracks. */
    private fun facts(s: Status): List<Pair<String, String>> {
        val sound = when {
            s.noSound != null -> getString(R.string.sound_none) + ": " + s.noSound
            s.gaps > 0 -> getString(R.string.sound_cuts, s.gaps)
            else -> getString(R.string.sound_ok)
        }
        val midi = when {
            s.midiIn && s.midiOut -> R.string.midi_both
            s.midiOut -> R.string.midi_out
            s.midiIn -> R.string.midi_in
            else -> R.string.midi_off
        }
        return listOf(
            getString(R.string.sound) to sound,
            getString(R.string.engine) to "${s.load} %",
            getString(R.string.midi) to getString(midi),
            getString(R.string.battery) to battery(),
        )
    }

    private fun battery(): String {
        val b = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED)) ?: return ""
        val level = b.getIntExtra(BatteryManager.EXTRA_LEVEL, 0) * 100 / b.getIntExtra(BatteryManager.EXTRA_SCALE, 100)
        val degrees = b.getIntExtra(BatteryManager.EXTRA_TEMPERATURE, 0) / 10
        val charging = if (b.getIntExtra(BatteryManager.EXTRA_PLUGGED, 0) != 0) " · " + getString(R.string.charging) else ""
        return "$level % · $degrees °C$charging"
    }

    private fun duration(): String {
        val minutes = ((SystemClock.elapsedRealtime() - PlayService.since) / 60_000).toInt()
        return if (minutes < 60) getString(R.string.minutes, minutes) else getString(R.string.hours, minutes / 60, minutes % 60)
    }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        lay()
        val filter = IntentFilter(PERMISSION).apply { addAction(UsbManager.ACTION_USB_DEVICE_DETACHED) }
        registerReceiver(receiver, filter, RECEIVER_NOT_EXPORTED)
        // Before the USB permission: only with this one does Android offer to open Octachrome always (see the manifest).
        val recording = checkSelfPermission(Manifest.permission.RECORD_AUDIO) == PackageManager.PERMISSION_GRANTED
        if (!recording && saved == null) requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), 1)
        if (recording || usb.deviceList.values.any { it.isMk3() && usb.hasPermission(it) }) connect()
    }

    /** Whatever the answer: without it Octachrome plays the same, and Android asks each time the MK3 is plugged in. */
    override fun onRequestPermissionsResult(code: Int, permissions: Array<out String>, results: IntArray) {
        super.onRequestPermissionsResult(code, permissions, results)
        connect()
    }

    private fun lay() {
        panel = Panel(this, ::reconnect, ::quit)
        setContentView(panel)
    }

    override fun onConfigurationChanged(now: Configuration) {
        super.onConfigurationChanged(now)
        lay()
    }

    private fun reconnect() {
        val device = usb.deviceList.values.firstOrNull { it.isMk3() } ?: return
        asked = null
        if (usb.hasPermission(device)) PlayService.reconnect(this) else connect()
    }

    private fun quit() {
        val end = {
            PlayService.quit(this)
            finishAndRemoveTask()
        }
        if (Native.state() == 0) return end()
        AlertDialog.Builder(this, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(R.string.quit_title)
            .setMessage(R.string.quit_text)
            .setPositiveButton(R.string.quit) { _, _ -> end() }
            .setNegativeButton(R.string.cancel, null)
            .show()
    }

    /** The MK3 was plugged in with the app already open. */
    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        connect()
    }

    override fun onStart() {
        super.onStart()
        handler.post(refresh)
    }

    override fun onStop() {
        handler.removeCallbacks(refresh)
        super.onStop()
    }

    override fun onDestroy() {
        unregisterReceiver(receiver)
        super.onDestroy()
    }

    private fun connect() {
        val device = usb.deviceList.values.firstOrNull { it.isMk3() } ?: return
        if (device == PlayService.playing) return
        if (!usb.hasPermission(device)) {
            message = if (asked == device) R.string.denied else R.string.allow
            if (asked != device) {
                asked = device
                // Mutable because the system writes its answer in it.
                val answer = Intent(PERMISSION).setPackage(packageName)
                usb.requestPermission(device, PendingIntent.getBroadcast(this, 0, answer, PendingIntent.FLAG_MUTABLE))
            }
            return
        }
        message = R.string.failed // what is left on the screen if it cannot even start
        PlayService.start(this)
    }

    private companion object {
        const val PERMISSION = "app.octachrome.USB_PERMISSION"
    }
}
