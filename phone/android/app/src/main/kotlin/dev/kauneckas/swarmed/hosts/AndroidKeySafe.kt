package dev.kauneckas.swarmed.hosts

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.security.keystore.UserNotAuthenticatedException
import android.util.Log
import androidx.annotation.RequiresApi
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.InvalidKeyException
import java.security.KeyStore
import java.security.ProviderException
import java.security.UnrecoverableKeyException
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Encrypts with one [key] in the Android Keystore, which nobody can take out of the phone, not even
 * the app.
 *
 * - **It asks for no unlock.** The app is to tell a host a new address for notices while it is in the
 *   background and the phone lies locked, and what was typed is kept as the phone is locked.
 * - **What it encrypts is bound** to a host, and to more where the caller says so. So no file can be
 *   passed off as another's.
 * - **[Key] says whether one that does not work may be replaced.**
 * - **A key that is not found may be there all the same before Android 12.** Android 10 and 11 give
 *   the same answer where there is none and where the Keystore did not say, as while its service starts
 *   anew. To make a key deletes the old one there first, so it would be gone for good if the service is
 *   back by then. So [sealWithKept] makes none on these two. Since Android 12 the Keystore throws where
 *   it does not know, and only a key that is not there is not found. All of this is known from Android's
 *   source: nobody saw a key go like this.
 */
class AndroidKeySafe(
    private val key: Key,
    /** Whether there is none where the Keystore finds none. */
    private val missingIsCertain: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S,
) : KeySafe {
    /** The keys that the app has. */
    enum class Key(
        /** Its name in the Keystore. Under another one nothing can be read that it has encrypted. */
        val alias: String,
        /** Whether another may take its place once it does not encrypt any more. */
        internal val isReplaceable: Boolean,
    ) {
        /**
         * For the keys that hosts know the phone by. One that does not work is never replaced: that would
         * make each of them unreadable for good, and with it each pairing. Where it is not found,
         * [Phones] says when another may be made.
         */
        Hosts("hosts", isReplaceable = false),

        /**
         * For what was typed and not sent. One that does not encrypt would keep every text from the disk
         * from then on, which is worse than to lose those that lie there.
         */
        Drafts("drafts", isReplaceable = true),

        /**
         * For where the hosts' pushes go, and what those are encrypted with. The push service gives out
         * another address over the next link, in place of one that cannot be read any more.
         */
        Notices("notices", isReplaceable = true),

        /**
         * For what another app shared and no page has put anywhere yet. One that does not encrypt would keep
         * every share from the disk from then on, which is worse than to lose the one that lies there.
         */
        Share("share", isReplaceable = true),
        ;

        /**
         * Held while this key is looked for and made, which is one step. Two who both find none would else
         * make one each: the second takes the place of the first, and nobody can read any more what that
         * one has encrypted. It is the key's and not a safe's, since every safe for it has the same one.
         *
         * **It is held for that alone.** To encrypt may go on beside it, also with a key that is replaced
         * right after: that counts up [keysMade] before this is let go, and `DraftsFile.put` reads it before
         * it has anything encrypted. So a file of the old key is known as one, and its next write mends it.
         *
         * **Nobody may wait for it on the main thread.** The Keystore can take long to make a key, so
         * [seal] and [sealWithKept] are for where the disk is written.
         */
        internal val making = Any()
    }

    /**
     * Once is enough: if the new one does not work either, it is not the key's fault. It is for who holds
     * [Key.making].
     */
    private var wasReplaced = false
    private val made = AtomicInteger()

    override val keysMade: Int get() = made.get()

    override fun seal(
        secret: ByteArray,
        boundTo: ByteArray,
    ): ByteArray? {
        var why: Exception? = null
        val sealed = orNull({ why = it }) { sealed(keptOrMade(), secret, boundTo) }
        val mayBeTheKey = key.isReplaceable && why?.isOfTheKey() == true
        return if (sealed == null && mayBeTheKey) again(secret, boundTo) else sealed
    }

    override fun sealWithKept(
        secret: ByteArray,
        boundTo: ByteArray,
    ): Sealed {
        var isFound = true
        val sealed =
            orNull {
                val found =
                    synchronized(key.making) { kept() ?: if (missingIsCertain) made() else null }
                isFound = found != null
                found?.let { sealed(it, secret, boundTo) }
            }
        return when {
            sealed != null -> Sealed.With(sealed)
            isFound -> Sealed.Not
            else -> Sealed.KeyNotFound
        }
    }

    override fun open(
        sealed: ByteArray,
        boundTo: ByteArray,
    ): ByteArray? {
        if (sealed.size <= IV_BYTES) return null
        return orNull {
            val key = kept() ?: return@orNull null
            val iv = GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES)
            fromKeystore {
                val cipher = Cipher.getInstance(CIPHER)
                cipher.init(Cipher.DECRYPT_MODE, key, iv)
                cipher.updateAAD(boundTo)
                cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES)
            }
        }
    }

    /** With a new key, or with the one that another call has put there meanwhile. */
    private fun again(
        secret: ByteArray,
        boundTo: ByteArray,
    ): ByteArray? = orNull { sealed(replaced(), secret, boundTo) }

    /** Who comes second finds the new one: the first holds the lock until that is there. */
    private fun replaced(): SecretKey =
        synchronized(key.making) {
            val isFirst = !wasReplaced
            wasReplaced = true
            if (isFirst) made() else keptOrMade()
        }

    private fun keptOrMade(): SecretKey = synchronized(key.making) { kept() ?: made() }

    private fun sealed(
        key: SecretKey,
        secret: ByteArray,
        boundTo: ByteArray,
    ): ByteArray =
        fromKeystore {
            val cipher = Cipher.getInstance(CIPHER)
            cipher.init(Cipher.ENCRYPT_MODE, key)
            cipher.updateAAD(boundTo)
            cipher.iv + cipher.doFinal(secret)
        }

    /** Null where it is not found: see [missingIsCertain]. */
    private fun kept(): SecretKey? =
        fromKeystore {
            val store = KeyStore.getInstance(STORE).apply { load(null) }
            store.getKey(key.alias, null) as SecretKey?
        }

    /**
     * It takes the place of one that is there. Before Android 12 that one is deleted first, so it is gone
     * also where this fails.
     */
    private fun made(): SecretKey {
        val uses = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val spec =
            KeyGenParameterSpec
                .Builder(key.alias, uses)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(KEY_BITS)
                .build()
        return fromKeystore {
            val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE)
            generator.init(spec)
            try {
                generator.generateKey()
            } finally {
                // Only now, so that nothing encrypted with the old one passes for that of the new one.
                made.incrementAndGet()
            }
        }
    }

    /** What the Keystore gives, or null for each way in which it [fails]. */
    private fun orNull(
        fails: (Exception) -> Unit = {},
        asks: () -> ByteArray?,
    ): ByteArray? =
        try {
            asks()
        } catch (error: GeneralSecurityException) {
            failed(error, fails)
        } catch (error: IOException) {
            failed(error, fails)
        } catch (error: ProviderException) {
            // What the Keystore throws when the system's part of it fails.
            failed(error, fails)
        }

    private fun failed(
        why: Exception,
        fails: (Exception) -> Unit,
    ): ByteArray? {
        Log.w("Swarmed", "The Keystore did not do it: ${why.javaClass.simpleName}")
        fails(why)
        return null
    }

    companion object {
        const val STORE = "AndroidKeyStore"
        private const val CIPHER = "AES/GCM/NoPadding"
        private const val KEY_BITS = 256
        private const val TAG_BITS = 128
        private const val IV_BYTES = 12
    }
}

/** The Keystore's service is not there. Nobody can say then whether there is a key, or how it is. */
internal class NoKeystore(
    why: RuntimeException,
) : GeneralSecurityException("the service is not there", why)

/**
 * What one question to the Keystore gives. Where Android's Keystore is not there, as while it starts anew,
 * Android's own code ends with one of two exceptions, and each of them would end the app:
 *
 * - **A [NullPointerException]** where that code uses the null that it has in the Keystore's place.
 * - **An [IllegalStateException]** where it looks for that null first and says so.
 *
 * Which of them it is depends on how a phone's Android was built, so both count on every version. All of
 * this is known from Android's source alone. They are caught right here and nowhere else, so that one
 * from a mistake in the app's own code is not taken for it. An [IllegalStateException] comes from a cipher
 * that is used wrongly too. The tests would show that, since nothing could be encrypted then.
 */
internal fun <T> fromKeystore(asks: () -> T): T =
    try {
        asks()
    } catch (expected: NullPointerException) {
        throw NoKeystore(expected)
    } catch (expected: IllegalStateException) {
        throw NoKeystore(expected)
    }

/**
 * Whether Android says that it is the key that does not work. Whatever else fails, another key would do
 * no better, and what the old one has encrypted would be lost for nothing.
 *
 * - **That there is no Keystore** is never the key's, on any version ([NoKeystore]). The next question may
 *   reach it again, and another key would take the place of one that works.
 * - **Before Android 13** it does not say what else it was, so each other failure counts as the key's.
 * - **Since then** its own [KeyStoreException][android.security.KeyStoreException] says whether it was the
 *   system, or only for now. A few that it lists beside those of the key are not the key's either, such
 *   as too little memory in the phone's security chip: an app cannot tell them apart.
 * - **Without that one** it is the key's only where Android calls the key useless. That the phone is
 *   locked, or that the Keystore is busy or not there, comes without it too.
 */
internal fun Exception.isOfTheKey(): Boolean =
    when {
        this is NoKeystore -> false
        Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU -> true
        else -> isSaidToBeOfTheKey()
    }

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
private fun Exception.isSaidToBeOfTheKey(): Boolean {
    val all = generateSequence<Throwable>(this) { it.cause }.toList()
    val said = all.filterIsInstance<android.security.KeyStoreException>()
    return when {
        said.isNotEmpty() -> said.none { it.isOfTheSystem() }
        all.any { it is UserNotAuthenticatedException || it is ProviderException } -> false
        else -> all.any { it is InvalidKeyException || it is UnrecoverableKeyException }
    }
}

@RequiresApi(Build.VERSION_CODES.TIRAMISU)
private fun android.security.KeyStoreException.isOfTheSystem(): Boolean =
    isSystemError || isTransientFailure || requiresUserAuthentication()
