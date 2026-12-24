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
import android.os.IBinder
import android.os.PowerManager

/**
 * Holds the MK3 from the moment it is opened until it is unplugged. A foreground service because the music has to
 * go on with the screen off: without one, Android moves a sleeping app to the slow cores, where the engine does not fit.
 */
class PlayService : Service() {
    private var connections = emptyList<UsbDeviceConnection>()
    private var awake: PowerManager.WakeLock? = null

    private val unplugged = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java) == playing) stopSelf()
        }
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.app_name), NotificationManager.IMPORTANCE_LOW))
        registerReceiver(unplugged, IntentFilter(UsbManager.ACTION_USB_DEVICE_DETACHED), RECEIVER_NOT_EXPORTED)
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val open = PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE)
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.mark)
            .setContentTitle(getString(R.string.playing))
            .setContentIntent(open)
            .setOngoing(true)
            .build()
        startForeground(1, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE)
        val device = intent?.getParcelableExtra(UsbManager.EXTRA_DEVICE, UsbDevice::class.java)
        if (device == null) {
            stopSelf()
        } else if (device != playing) {
            play(device)
        }
        // Without the MK3 there is nothing to go on with: plugging it in starts it again.
        return START_NOT_STICKY
    }

    private fun play(device: UsbDevice) {
        release()
        // Two: one for the screens and the controls, one for the sound.
        val usb = getSystemService(UsbManager::class.java)
        connections = List(2) { usb.openDevice(device) }.filterNotNull()
        if (connections.size < 2) {
            stopSelf()
            return
        }
        playing = device
        awake = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "octachrome:playing").apply { acquire() }
        Native.start(connections[0].fileDescriptor, connections[1].fileDescriptor, filesDir.path)
    }

    /** First Octachrome lets go of the MK3, then the connections are closed. */
    private fun release() {
        Native.stop()
        connections.forEach { it.close() }
        connections = emptyList()
        awake?.release()
        awake = null
        playing = null
    }

    override fun onDestroy() {
        unregisterReceiver(unplugged)
        release()
        super.onDestroy()
    }

    companion object {
        private const val CHANNEL = "playing"

        /** The MK3 in use. Only touched from the main thread. */
        var playing: UsbDevice? = null
            private set

        fun start(context: Context, device: UsbDevice) {
            context.startForegroundService(Intent(context, PlayService::class.java).putExtra(UsbManager.EXTRA_DEVICE, device))
        }
    }
}
