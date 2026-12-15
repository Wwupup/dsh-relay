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

// Only the exact HTTPS dashboard may pin the destination or request challenge proofs.
// No generic native interface, arbitrary signing, private-key export or subframes.
internal object DeviceKey {
  private const val ORIGIN = "https://tauri.localhost"
  private const val ALIAS = "relay-p256-v1"
  private val worker = Executors.newSingleThreadExecutor()
  private val challenge = Regex("[0-9a-f]{64}\\n([0-9]{10}|[0-9a-f]{64})?")

  var gateway: String? = null
    private set
  private external fun pinGateway(address: Int): Boolean

  private fun bind(ip: String): Boolean {
    val parts = ip.split('.')
    if (ip.length > 15 || parts.size != 4) return false
    var address = 0
    for (part in parts) {
      val byte = part.toIntOrNull() ?: return false
      if (byte !in 0..255 || byte.toString() != part) return false
      address = (address shl 8) or byte
    }
    if (!pinGateway(address)) return false
    gateway = ip
    return true
  }

  fun install(view: WebView) {
    if (!WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) return
    WebViewCompat.addWebMessageListener(view, "RelayGateway", setOf(ORIGIN)) { _, msg, origin, main, reply ->
      if (main && origin.toString().trimEnd('/') == ORIGIN) {
        reply.postMessage(if (bind(msg.data.orEmpty())) "ok" else "denied")
      }
    }
    WebViewCompat.addWebMessageListener(view, "RelayKey", setOf(ORIGIN)) { webView, msg, origin, main, reply ->
      if (!main || origin.toString().trimEnd('/') != ORIGIN) return@addWebMessageListener
      val data = msg.data ?: return@addWebMessageListener
      if (data.length > 129 || !challenge.matches(data)) return@addWebMessageListener
      val ip = gateway ?: return@addWebMessageListener
      val resolver = webView.context.contentResolver
      worker.execute {
        val response = try {
          val proof = sign(data, ip)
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
  private fun sign(challenge: String, ip: String): String {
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
      update("DSH Relay v1\nhttps://$ip\n$challenge".toByteArray(Charsets.UTF_8))
    }.sign()
    return "$key:${sig.hex()}"
  }
}
