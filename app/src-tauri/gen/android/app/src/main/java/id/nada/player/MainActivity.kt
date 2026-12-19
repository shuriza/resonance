package id.nada.player

import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    // Tampilan web tidak digambar di bawah bilah status, bilah navigasi, dan papan ketik. WebView lama
    // tidak melaporkan ukurannya ke CSS, jadi ruangnya disediakan di sini.
    ViewCompat.setOnApplyWindowInsetsListener(findViewById<View>(android.R.id.content)) { view, insets ->
      val area = insets.getInsets(
        WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime()
      )
      view.setPadding(area.left, area.top, area.right, area.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }

  /** Tombol kembali di halaman pertama hanya menyembunyikan aplikasi, supaya musik tidak ikut berhenti. */
  override fun finishAfterTransition() {
    if (!moveTaskToBack(false)) super.finishAfterTransition()
  }
}
