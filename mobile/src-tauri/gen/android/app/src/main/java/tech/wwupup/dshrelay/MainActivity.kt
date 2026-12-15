package tech.wwupup.dshrelay

import android.os.Bundle
import android.view.View
import android.webkit.WebSettings
import android.webkit.WebView
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

// Only Android window integration lives here. Routing and screens are shared.
class MainActivity : TauriActivity() {
  private var boardBack: androidx.activity.OnBackPressedCallback? = null

  override fun onWebViewHistoryChanged(webView: WebView) {
    super.onWebViewHistoryChanged(webView)
    val current = android.net.Uri.parse(webView.url.orEmpty())
    boardBack?.isEnabled = current.host == android.net.Uri.parse(BuildConfig.RELAY_ORIGIN).host &&
      (current.path == "/" || !webView.canGoBack())
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    DeviceKey.install(webView)
    // WebView may discard the first history entry when the single PC opens automatically.
    val returnToBoard = object : androidx.activity.OnBackPressedCallback(false) {
      override fun handleOnBackPressed() {
        webView.loadUrl("https://tauri.localhost/index.html")
      }
    }
    onBackPressedDispatcher.addCallback(this, returnToBoard)
    boardBack = returnToBoard
    webView.settings.apply {
      allowFileAccess = false
      allowContentAccess = false
      mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
      javaScriptCanOpenWindowsAutomatically = false
      setGeolocationEnabled(false)
    }
    // Apply insets to the container, not the scrolling document.
    val content = findViewById<View>(android.R.id.content)
    ViewCompat.setOnApplyWindowInsetsListener(content) { view, insets ->
      val safe = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime())
      view.setPadding(safe.left, safe.top, safe.right, safe.bottom)
      WindowInsetsCompat.CONSUMED
    }
  }
}


