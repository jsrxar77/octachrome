package app.octachrome

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.hardware.usb.UsbDevice
import android.hardware.usb.UsbDeviceConnection
import android.hardware.usb.UsbManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock

/**
 * Holds the MK3 while it is plugged in, and what is being played also while it is not. A foreground service because the
 * music has to go on with the screen off: without one, Android moves a sleeping app to the slow cores, where the engine
 * does not fit.
 */
class PlayService : Service() {
    private val usb by lazy { getSystemService(UsbManager::class.java) }
    private val handler = Handler(Looper.getMainLooper())
    private var connections = emptyList<UsbDeviceConnection>()
    private var awake: PowerManager.WakeLock? = null

    /** What is left of the tries to open an MK3 that was just plugged in (the system takes a moment to allow it). */
    private var tries = 0

    private val plugs = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val device = intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java) ?: return
            when (intent.action) {
                UsbManager.ACTION_USB_DEVICE_DETACHED -> if (device == playing) release()
                UsbManager.ACTION_USB_DEVICE_ATTACHED -> if (device.isMk3()) {
                    tries = 10
                    handler.post(open)
                }
            }
        }
    }

    /** Opens the MK3 that is plugged in, if the app may. With the screen off nobody else would: the activity sleeps. */
    private val open = object : Runnable {
        override fun run() {
            handler.removeCallbacks(this)
            val device = usb.deviceList.values.firstOrNull { it.isMk3() } ?: return
            if (device == playing) return
            if (usb.hasPermission(device) && play(device)) return
            if (--tries > 0) handler.postDelayed(this, 500)
        }
    }

    /** The MK3 can stop answering and still be there (it resets itself if it lacks current): open it again. */
    private val watch = object : Runnable {
        override fun run() {
            val device = playing
            if (device != null && Native.state() == Native.FAILED) {
                release()
                tries = 10
                handler.postDelayed(open, 2000)
            }
            handler.postDelayed(this, 1000)
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.app_name), NotificationManager.IMPORTANCE_LOW))
        val filter = IntentFilter(UsbManager.ACTION_USB_DEVICE_DETACHED).apply { addAction(UsbManager.ACTION_USB_DEVICE_ATTACHED) }
        registerReceiver(plugs, filter, RECEIVER_NOT_EXPORTED)
        handler.postDelayed(watch, 1000)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        startForeground(1, notification(R.string.playing), ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        tries = 10
        if (intent?.action == RECONNECT) {
            release()
            handler.postDelayed(open, 500)
        } else {
            open.run()
        }
        // Killed by the system, what was being played is gone: plugging the MK3 in starts it again.
        return START_NOT_STICKY
    }

    private fun notification(text: Int): Notification {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.mark)
            .setContentTitle(getString(text))
            .setContentIntent(open)
            .setOngoing(true)
            .build()
    }

    private fun play(device: UsbDevice): Boolean {
        release()
        // Two: one for the screens and the controls, one for the sound.
        val opened = List(2) { usb.openDevice(device) }.filterNotNull()
        if (opened.size < 2) {
            opened.forEach { it.close() }
            return false
        }
        connections = opened
        playing = device
        since = SystemClock.elapsedRealtime()
        awake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "octachrome:playing").apply { acquire() }
        Native.start(opened[0].fileDescriptor, opened[1].fileDescriptor, filesDir.path)
        getSystemService(NotificationManager::class.java).notify(1, notification(R.string.playing))
        return true
    }

    /** First Octachrome lets go of the MK3, then the connections are closed. The device may sleep until it is back. */
    private fun release() {
        if (playing == null) return
        Native.release()
        connections.forEach { it.close() }
        connections = emptyList()
        playing = null
        awake?.release()
        awake = null
        getSystemService(NotificationManager::class.java).notify(1, notification(R.string.waiting))
    }

    /** Closed from the list of recent apps: with the MK3 in use the music goes on; without it, that is the end. */
    override fun onTaskRemoved(rootIntent: Intent?) {
        if (playing == null) stopSelf()
    }

    override fun onDestroy() {
        handler.removeCallbacksAndMessages(null)
        unregisterReceiver(plugs)
        release()
        Native.stop()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "playing"
        private const val RECONNECT = "reconnect"

        /** The MK3 in use. Only touched from the main thread. */
        var playing: UsbDevice? = null
            private set

        /** When the MK3 in use was opened, on the clock of `SystemClock.elapsedRealtime`. */
        var since = 0L
            private set

        fun start(context: Context) {
            context.startForegroundService(Intent(context, PlayService::class.java))
        }

        /** Let go of the MK3 and open it again. The music goes on where it was. */
        fun reconnect(context: Context) {
            context.startForegroundService(Intent(context, PlayService::class.java).setAction(RECONNECT))
        }

        /** The end: what was being played and not saved is lost. */
        fun quit(context: Context) {
            context.stopService(Intent(context, PlayService::class.java))
        }
    }
}

fun UsbDevice.isMk3() = vendorId == 0x17cc && productId == 0x1600
