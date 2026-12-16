package app.imkitchen.securestore

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Small secrets (the session token), encrypted at rest: each value is sealed
 * with AES-256-GCM under a key the Android Keystore generates and never
 * hands out, then written to a private SharedPreferences file as
 * `base64(iv || ciphertext)`.
 */
internal object SecureStore {
    private const val KEYSTORE = "AndroidKeyStore"
    private const val KEY_ALIAS = "app.imkitchen.securestore"
    private const val PREFS = "app.imkitchen.securestore"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
    private const val IV_BYTES = 12
    private const val TAG_BITS = 128

    /**
     * What `key` holds, `null` when it holds nothing. A value that no longer
     * decrypts (the file restored from a backup onto a device whose Keystore
     * holds another key, or a key the system dropped) is forgotten and reads
     * as nothing.
     */
    @Synchronized
    fun get(context: Context, key: String): String? {
        val prefs = prefs(context)
        val sealed = prefs.getString(key, null) ?: return null
        return try {
            val bytes = Base64.decode(sealed, Base64.NO_WRAP)
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES))
            // The name of the entry is authenticated: a value moved under
            // another key does not open.
            cipher.updateAAD(key.toByteArray(Charsets.UTF_8))
            String(cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES), Charsets.UTF_8)
        } catch (e: Exception) {
            prefs.edit().remove(key).apply()
            null
        }
    }

    @Synchronized
    fun set(context: Context, key: String, value: String) {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        // The Keystore draws the IV itself, a new one for every value.
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        cipher.updateAAD(key.toByteArray(Charsets.UTF_8))
        val sealed = cipher.iv + cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        val written = prefs(context).edit()
            .putString(key, Base64.encodeToString(sealed, Base64.NO_WRAP))
            .commit()
        check(written) { "cannot write $PREFS" }
    }

    @Synchronized
    fun remove(context: Context, key: String) {
        val written = prefs(context).edit().remove(key).commit()
        check(written) { "cannot write $PREFS" }
    }

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS, Context.MODE_PRIVATE)

    private fun secretKey(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (keyStore.getKey(KEY_ALIAS, null) as? SecretKey)?.let { return it }
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(
                KEY_ALIAS,
                KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
            )
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build()
        )
        return generator.generateKey()
    }
}
