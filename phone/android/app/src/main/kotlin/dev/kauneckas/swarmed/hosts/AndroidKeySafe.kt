package dev.kauneckas.swarmed.hosts

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.ProviderException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Encrypts with one key in the Android Keystore, which nobody can take out of the phone, not even
 * the app.
 *
 * - **It asks for no unlock.** The app is to tell a host a new address for notices while it is in the
 *   background and the phone lies locked.
 * - **What it encrypts is bound to the host,** so that no file can be passed off as another's.
 * - **A key that is there and does not work is never replaced** by a new one, which would make every
 *   host's key unreadable for good.
 */
class AndroidKeySafe : KeySafe {
    override fun seal(
        secret: ByteArray,
        host: HostId,
    ): ByteArray? =
        orNull {
            val cipher = Cipher.getInstance(CIPHER)
            cipher.init(Cipher.ENCRYPT_MODE, kept() ?: made())
            cipher.updateAAD(host.bytes())
            cipher.iv + cipher.doFinal(secret)
        }

    override fun open(
        sealed: ByteArray,
        host: HostId,
    ): ByteArray? {
        if (sealed.size <= IV_BYTES) return null
        return orNull {
            val key = kept() ?: return@orNull null
            val cipher = Cipher.getInstance(CIPHER)
            cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
            cipher.updateAAD(host.bytes())
            cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES)
        }
    }

    private fun kept(): SecretKey? {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        return store.getKey(ALIAS, null) as SecretKey?
    }

    private fun made(): SecretKey {
        val uses = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val key =
            KeyGenParameterSpec
                .Builder(ALIAS, uses)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(KEY_BITS)
                .build()
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE)
        generator.init(key)
        return generator.generateKey()
    }

    /** What the Keystore gives, or null for each way in which it fails. */
    private fun orNull(asks: () -> ByteArray?): ByteArray? =
        try {
            asks()
        } catch (error: GeneralSecurityException) {
            failed(error)
        } catch (error: IOException) {
            failed(error)
        } catch (error: ProviderException) {
            // What the Keystore throws when the system's part of it fails.
            failed(error)
        }

    private fun failed(why: Exception): ByteArray? {
        Log.w("Swarmed", "The Keystore did not do it: ${why.javaClass.simpleName}")
        return null
    }

    companion object {
        /** The name of the key in the Keystore. Under another one no host's key can be read. */
        const val ALIAS = "hosts"
        const val STORE = "AndroidKeyStore"
        private const val CIPHER = "AES/GCM/NoPadding"
        private const val KEY_BITS = 256
        private const val TAG_BITS = 128
        private const val IV_BYTES = 12
    }
}
