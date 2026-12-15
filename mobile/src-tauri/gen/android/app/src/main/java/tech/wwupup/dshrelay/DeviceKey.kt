package tech.wwupup.dshrelay

import android.os.Build
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.webkit.WebView
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec
import java.util.concurrent.Executors

// The only messages exposed to the exact HTTPS dashboard are challenge proofs.
// No generic native interface, arbitrary signing, private-key export or subframes.
internal object DeviceKey {
  private const val ORIGIN = "https://tauri.localhost"
  private const val ALIAS = "relay-p256-v1"
  private val worker = Executors.newSingleThreadExecutor()
  private val challenge = Regex("[0-9a-f]{64}\\n([0-9]{10}|[0-9a-f]{64})?")

  fun install(view: WebView) {
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
    WebViewCompat.addWebMessageListener(view, "RelayKey", setOf(ORIGIN)) { webView, msg, origin, main, reply ->
      if (!main || origin.toString().trimEnd('/') != ORIGIN) return@addWebMessageListener
      val data = msg.data ?: return@addWebMessageListener
      if (data.length > 129 || !challenge.matches(data)) return@addWebMessageListener
      val resolver = webView.context.contentResolver
      worker.execute {
        val response = try {
          val proof = sign(data)
          // Send a display name only during enrollment. No hardware identifiers.
          if (data.endsWith('\n')) proof else {
            val name = runCatching { Settings.Global.getString(resolver, Settings.Global.DEVICE_NAME) }
              .getOrNull()?.trim()?.takeIf { it.isNotEmpty() } ?: "${Build.BRAND} ${Build.MODEL}"
            "$proof:${name.take(64)}"
          }
        } catch (_: Exception) { "error" }
        webView.post { reply.postMessage(response) }
      }
    }
  }

  private fun ByteArray.hex() = joinToString("") { (it.toInt() and 255).toString(16).padStart(2, '0') }
  private fun sign(challenge: String): String {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    if (!store.containsAlias(ALIAS)) {
      if (challenge.endsWith('\n')) return "missing"
      val generator = KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, "AndroidKeyStore")
      generator.initialize(KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
        .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
        .setDigests(KeyProperties.DIGEST_SHA256).build())
      generator.generateKeyPair()
    }
    val point = (store.getCertificate(ALIAS).publicKey as ECPublicKey).w
    val key = "04" + point.affineX.toString(16).padStart(64,'0') + point.affineY.toString(16).padStart(64,'0')
    val sig = Signature.getInstance("SHA256withECDSA").apply {
      initSign(store.getKey(ALIAS, null) as PrivateKey)
      update("DSH Relay v1\n${BuildConfig.RELAY_ORIGIN}\n$challenge".toByteArray(Charsets.UTF_8))
    }.sign()
    return "$key:${sig.hex()}"
  }
}
