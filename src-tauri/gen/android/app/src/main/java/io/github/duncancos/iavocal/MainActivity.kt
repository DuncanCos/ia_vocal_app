package io.github.duncancos.iavocal

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.content.ContextCompat
import androidx.lifecycle.Lifecycle

/** Les méthodes publiques sont appelées par le programme (`src-tauri/src/android.rs`). */
class MainActivity : TauriActivity() {
  private var downloading = false
  private var page: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    // En haut, la moitié claire de la personne en face ; en bas, la mienne, sombre.
    enableEdgeToEdge(
      SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
      SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    page = webView
  }

  /** Taille de police changée dans Android : la suivre sans couper la conversation. */
  override fun onConfigurationChanged(newConfig: Configuration) {
    super.onConfigurationChanged(newConfig)
    page?.settings?.textZoom = (newConfig.fontScale * 100).toInt()
  }

  private val visible get() = lifecycle.currentState.isAtLeast(Lifecycle.State.STARTED)

  fun keepAwake(on: Int) {
    if (on == 1) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
  }

  fun openAppSettings() {
    startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)))
  }

  fun downloading(percent: Int) {
    if (downloading) {
      DownloadService.manager(this).notify(DownloadService.ID, DownloadService.progress(this, percent))
      return
    }
    if (!visible) return // Android refuse de démarrer un service depuis l'arrière-plan
    downloading = true
    DownloadService.manager(this).cancel(DownloadService.ENDED)
    ContextCompat.startForegroundService(this, Intent(this, DownloadService::class.java).putExtra(DownloadService.PERCENT, percent))
    // Sans cette autorisation le téléchargement continue, mais sans rien montrer.
    if (Build.VERSION.SDK_INT >= 33 && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
      requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), 1)
    }
  }

  fun downloadEnded(ok: Int) {
    downloading = false
    stopService(Intent(this, DownloadService::class.java))
    if (!visible) DownloadService.manager(this).notify(DownloadService.ENDED, DownloadService.ended(this, ok == 1))
  }
}
