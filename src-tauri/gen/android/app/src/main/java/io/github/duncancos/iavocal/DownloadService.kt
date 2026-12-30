package io.github.duncancos.iavocal

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

/**
 * Ne télécharge rien : le programme Rust s'en charge. Tant que ce service et sa
 * notification existent, Android ne coupe pas le réseau d'une application quittée.
 */
class DownloadService : Service() {
  override fun onBind(intent: Intent?): IBinder? = null

  override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
    val type = if (Build.VERSION.SDK_INT >= 29) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
    ServiceCompat.startForeground(this, ID, progress(this, intent?.getIntExtra(PERCENT, 0) ?: 0), type)
    return START_NOT_STICKY
  }

  /** Android limite ces services à quelques heures : le téléchargement reprendra au retour. */
  override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

  companion object {
    const val ID = 1
    const val ENDED = 2
    const val PERCENT = "percent"
    private const val CHANNEL = "telechargement"

    fun manager(c: Context): NotificationManager = c.getSystemService(NotificationManager::class.java)

    private fun builder(c: Context): NotificationCompat.Builder {
      val channel = NotificationChannel(CHANNEL, "Téléchargement", NotificationManager.IMPORTANCE_LOW)
      manager(c).createNotificationChannel(channel)
      val open = Intent(c, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP)
      return NotificationCompat.Builder(c, CHANNEL)
        .setSmallIcon(R.drawable.ic_notification)
        .setColor(c.getColor(R.color.fond))
        .setContentIntent(PendingIntent.getActivity(c, 0, open, PendingIntent.FLAG_IMMUTABLE))
    }

    fun progress(c: Context, percent: Int): Notification =
      builder(c)
        .setContentTitle("Téléchargement des voix et des traductions")
        .setContentText("$percent %")
        .setProgress(100, percent, false)
        .setOngoing(true)
        .setOnlyAlertOnce(true)
        .build()

    fun ended(c: Context, ok: Boolean): Notification =
      builder(c)
        .setContentTitle(if (ok) "IA Vocal est prêt" else "Téléchargement interrompu")
        .setContentText(if (ok) "Touche pour commencer à parler." else "Ce qui est reçu est gardé. Touche pour reprendre.")
        .setAutoCancel(true)
        .build()
  }
}
