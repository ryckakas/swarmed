package dev.kauneckas.swarmed.hosts

import android.os.Build
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.UserNotAuthenticatedException
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter
import java.io.IOException
import java.security.InvalidKeyException
import java.security.KeyStoreException
import java.security.ProviderException
import java.security.UnrecoverableKeyException
import javax.crypto.AEADBadTagException
import javax.crypto.IllegalBlockSizeException

/**
 * Which failures of the Keystore cost a key: each as Android has it in its own code, from Android 13 to
 * 16. A device brings about few of them.
 */
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class WhoseFaultTest {
    @Test
    fun `it is the key's where Android names the key`() {
        val failures =
            mapOf(
                "it cannot be decrypted" to InvalidKeyException("failed", said(INVALID_KEY_BLOB)),
                "it cannot be read" to
                    UnrecoverableKeyException("failed").because(said(VALUE_CORRUPTED)),
                "it is of another kind" to
                    InvalidKeyException("failed", said(INCOMPATIBLE_BLOCK_MODE)),
                "it went in the middle" to IllegalBlockSizeException().because(said(KEY_NOT_FOUND)),
                "it was found so as the text was encrypted" to
                    IllegalBlockSizeException()
                        .because(InvalidKeyException("failed", said(INVALID_KEY_BLOB))),
                "it was made useless" to KeyPermanentlyInvalidatedException(),
                "the same, as it is looked for" to UnrecoverableKeyException("invalidated"),
            )
        for ((what, failure) in failures) assertEquals(what, true, failure.isOfTheKey())
    }

    @Test
    fun `it is not where Android names the system, or says only for now, or nothing`() {
        val failures =
            mapOf(
                "the system failed" to InvalidKeyException("failed", said(SYSTEM_ERROR)),
                "nobody knows" to InvalidKeyException("failed", said(UNKNOWN_ERROR)),
                "the chip does not answer" to
                    UnrecoverableKeyException("failed").because(said(NO_ANSWER)),
                "too much at once" to IllegalBlockSizeException().because(said(INVALID_HANDLE)),
                "locked" to InvalidKeyException("failed", said(LOCKED)),
                "locked, without a cause" to UserNotAuthenticatedException(),
                "the same in the middle" to
                    AEADBadTagException().because(UserNotAuthenticatedException()),
                "busy" to ProviderException("busy"),
                "busy, as the key is prepared" to InvalidKeyException(ProviderException("busy")),
                "no connection" to ProviderException("Failed to communicate"),
                "the store does not open" to KeyStoreException("AndroidKeyStore not found"),
                "it cannot be read" to IOException(),
                "a block alone" to IllegalBlockSizeException(),
            )
        for ((what, failure) in failures) assertEquals(what, false, failure.isOfTheKey())
    }

    /** It says nothing there, and a key that does not work would keep every text from the disk. */
    @Test
    fun `before Android 13 each is taken for the key's`() {
        val failures =
            listOf(InvalidKeyException("failed"), ProviderException("busy"), IOException())
        val version = Build.VERSION.SDK_INT
        try {
            isOfVersion(Build.VERSION_CODES.S_V2)
            for (failure in failures) assertEquals("$failure", true, failure.isOfTheKey())
        } finally {
            isOfVersion(version)
        }
    }

    /** The tests have one Android alone, and this is all that is asked of it. */
    private fun isOfVersion(number: Int) =
        ReflectionHelpers.setStaticField(Build.VERSION::class.java, "SDK_INT", number)

    private fun <T : Exception> T.because(cause: Exception): T = apply { initCause(cause) }

    /**
     * What Android's own part says, by the number that the Keystore gives it. No app can make one, nor
     * name it before Android 13.
     */
    private fun said(number: Int): Exception =
        ReflectionHelpers.callConstructor(
            Class.forName("android.security.KeyStoreException").asSubclass(Exception::class.java),
            ClassParameter.from(Int::class.javaPrimitiveType, number),
            ClassParameter.from(String::class.java, "failed"),
        )

    /** Those of `ResponseCode` are above 0, and those of `ErrorCode`, the chip's own, below. */
    private companion object {
        const val LOCKED = 2
        const val SYSTEM_ERROR = 4
        const val KEY_NOT_FOUND = 7
        const val VALUE_CORRUPTED = 8
        const val INCOMPATIBLE_BLOCK_MODE = -8
        const val INVALID_HANDLE = -28
        const val INVALID_KEY_BLOB = -33
        const val NO_ANSWER = -49
        const val UNKNOWN_ERROR = -1000
    }
}
