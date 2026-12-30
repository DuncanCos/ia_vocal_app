package io.github.duncancos.iavocal

import android.graphics.Color
import android.os.Bundle
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    // En haut, la moitié claire de la personne en face ; en bas, la mienne, sombre.
    enableEdgeToEdge(
      SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT),
      SystemBarStyle.dark(Color.TRANSPARENT),
    )
    super.onCreate(savedInstanceState)
  }
}
