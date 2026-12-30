package dev.kauneckas.swarmed.lock

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.security.keystore.UserNotAuthenticatedException
import android.util.Log
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.fromKeystore
import dev.kauneckas.swarmed.hosts.isOfTheKey
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * A key in the Android Keystore that works only for [COUNTS_FOR] after the user unlocked the phone, or
 * proved in Android's dialog who they are. So whether it works tells the app whether they just did.
 *
 * - **It protects nothing.** What it encrypts is one byte that nobody keeps. So it may be lost at any
 *   time, and another is made then. The keys of the hosts and of unsent text ask for no unlock, and
 *   have nothing to do with this one ([AndroidKeySafe.Key]).
 * - **It is lost where the phone's screen lock is taken away,** also if there is another one later.
 * - **Not every unlock opens it.** Android counts the PIN, the pattern, the password and what it calls a
 *   strong biometric. The face unlock of many phones is a weaker one: the app asks after that.
 * - **It can take long,** so nobody [looks] on the main thread.
 */
internal class UnlockKey {
    /**
     * One at a time: a look can still go on when the next one comes, and two that find no key would
     * make one each.
     */
    @Synchronized
    fun looks(): KeySays =
        try {
            triesKept()
        } catch (error: GeneralSecurityException) {
            cannotTell(error)
        } catch (error: IOException) {
            cannotTell(error)
        } catch (expected: RuntimeException) {
            // Whatever a phone's own Keystore throws. It would end the app at each start, and nobody
            // would ever get to where the lock is turned off.
            cannotTell(expected)
        }

    /** With a new key in the place of one that is not there, or that will never work again. */
    private fun triesKept(): KeySays = keptSays() ?: madeAnew()

    /** Null without a key that works, or could after an unlock. */
    private fun keptSays(): KeySays? =
        try {
            kept()?.let(::tries)
        } catch (error: GeneralSecurityException) {
            when {
                error.isNotProven() -> KeySays.NotProven
                error.isLost() -> null.also { tell("The lock's key is lost", error) }
                else -> throw error
            }
        }

    /** The Keystore may look at the time only as the last of it is encrypted. */
    private fun tries(key: SecretKey): KeySays {
        fromKeystore {
            val cipher = Cipher.getInstance(CIPHER)
            cipher.init(Cipher.ENCRYPT_MODE, key)
            cipher.doFinal(ByteArray(1))
        }
        return KeySays.Usable
    }

    private fun kept(): SecretKey? =
        fromKeystore {
            val store = KeyStore.getInstance(AndroidKeySafe.STORE).apply { load(null) }
            store.getKey(ALIAS, null) as SecretKey?
        }

    private fun madeAnew(): KeySays {
        val spec =
            KeyGenParameterSpec
                .Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setUserAuthenticationRequired(true)
                .worksAfterAnUnlock()
                .build()
        fromKeystore {
            val algorithm = KeyProperties.KEY_ALGORITHM_AES
            val generator = KeyGenerator.getInstance(algorithm, AndroidKeySafe.STORE)
            generator.init(spec)
            generator.generateKey()
        }
        return KeySays.MadeAnew
    }

    private fun KeyGenParameterSpec.Builder.worksAfterAnUnlock(): KeyGenParameterSpec.Builder {
        val seconds = COUNTS_FOR.inWholeSeconds.toInt()
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val by = KeyProperties.AUTH_BIOMETRIC_STRONG or KeyProperties.AUTH_DEVICE_CREDENTIAL
            setUserAuthenticationParameters(seconds, by)
        } else {
            // The only way before Android 11, and it means the same two.
            @Suppress("DEPRECATION")
            setUserAuthenticationValidityDurationSeconds(seconds)
        }
    }

    private fun GeneralSecurityException.isNotProven() =
        generateSequence<Throwable>(this) { it.cause }.any { it is UserNotAuthenticatedException }

    private fun GeneralSecurityException.isLost() =
        this is KeyPermanentlyInvalidatedException || isOfTheKey()

    private fun cannotTell(why: Exception): KeySays {
        tell("The lock's key says nothing", why)
        return KeySays.CannotTell
    }

    /** By its kind alone, as for every other key. */
    private fun tell(
        what: String,
        why: Exception,
    ) {
        Log.w("Swarmed", "$what: ${why.javaClass.simpleName}")
    }

    internal companion object {
        /** Its name in the Keystore. */
        const val ALIAS = "unlock"
        private const val CIPHER = "AES/GCM/NoPadding"
    }
}
