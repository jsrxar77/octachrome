package app.octachrome

import android.app.Activity
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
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
 * permission, opens the MK3 and hands the connection to [Native].
 */
class MainActivity : Activity() {
    private val usb by lazy { getSystemService(UsbManager::class.java) }
    private val handler = Handler(Looper.getMainLooper())
    private lateinit var state: TextView
    private lateinit var detail: TextView

    /** The MK3 in use, and the one the player said no to (it is not asked again until it is replugged). */
    private var playing: UsbDevice? = null
    private var connections = emptyList<UsbDeviceConnection>()
    private var asked: UsbDevice? = null
    private var message = R.string.plug

    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val device = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
            when (intent.action) {
                PERMISSION -> connect()
                UsbManager.ACTION_USB_DEVICE_DETACHED -> if (device?.isMk3() == true) {
                    asked = null
                    release()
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
        release()
        super.onDestroy()
    }

    private fun connect() {
        val device = usb.deviceList.values.firstOrNull { it.isMk3() } ?: return
        if (device == playing) return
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
        release()
        // Two: one for the screens and the controls, one for the sound.
        val opened = List(2) { usb.openDevice(device) }.filterNotNull()
        if (opened.size < 2) {
            opened.forEach { it.close() }
            message = R.string.failed
            return
        }
        playing = device
        connections = opened
        Native.start(opened[0].fileDescriptor, opened[1].fileDescriptor, filesDir.path)
    }

    /** First Octachrome lets go of the MK3, then the connections are closed. */
    private fun release() {
        Native.stop()
        connections.forEach { it.close() }
        connections = emptyList()
        playing = null
    }

    private fun UsbDevice.isMk3() = vendorId == 0x17cc && productId == 0x1600

    private companion object {
        const val PERMISSION = "app.octachrome.USB_PERMISSION"
    }
}
