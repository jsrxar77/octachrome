package app.octachrome

import android.Manifest
import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbManager
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView

/**
 * Everything is played and seen on the MK3. This screen only says how it is going: it asks for the
 * permission and starts [PlayService], which goes on without it.
 */
class MainActivity : Activity() {
    private val usb by lazy { getSystemService(UsbManager::class.java) }
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var state: TextView
    private lateinit var detail: TextView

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

    private val refresh = object : Runnable {
        override fun run() {
            val now = when (Native.state()) {
                Native.OPENING -> R.string.opening
                Native.PLAYING -> R.string.playing
                Native.FAILED -> R.string.failed
                Native.WAITING -> if (message == R.string.allow || message == R.string.denied) message else R.string.waiting
                else -> message
            }
            state.setText(now)
            detail.text = Native.detail()
            handler.postDelayed(this, 500)
        }
    }

    override fun onCreate(saved: Bundle?) {
        super.onCreate(saved)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        state = TextView(this).apply { textSize = 24f; gravity = Gravity.CENTER }
        detail = TextView(this).apply { textSize = 14f; gravity = Gravity.CENTER; alpha = 0.6f; setPadding(0, 32, 0, 0) }
        setContentView(LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(48, 48, 48, 48)
            addView(state)
            addView(detail)
        })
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
