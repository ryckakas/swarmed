package dev.kauneckas.swarmed.hosts

import android.os.Build
import android.os.Build.VERSION_CODES.VANILLA_ICE_CREAM
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.UserNotAuthenticatedException
import org.robolectric.util.ReflectionHelpers
import java.io.InputStream
import java.io.OutputStream
import java.security.Key
import java.security.KeyStore
import java.security.KeyStoreSpi
import java.security.Provider
import java.security.SecureRandom
import java.security.Security
import java.security.UnrecoverableKeyException
import java.security.cert.Certificate
import java.security.spec.AlgorithmParameterSpec
import java.util.Collections
import java.util.Date
import java.util.Enumeration
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicInteger
import javax.crypto.KeyGenerator
import javax.crypto.KeyGeneratorSpi
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

/**
 * Stands in for the Android Keystore, which the computer that runs the tests has not. It does what
 * Android 10 and 11 do by their source: a look for a key that does not reach the Keystore says that there
 * is none, and to make a key deletes the one of the same name first. Where Android's Keystore is not there,
 * each question ends with what the version that is run throws then ([withoutService]).
 *
 * More than one thread may ask it at the same time, as in the app, and a test can hold each of them where
 * it matters ([comesTo]).
 */
internal class StandInKeystore {
    /** What can become of a question to it. */
    enum class Away {
        /** A look for a key finds none. */
        NotReached,

        NoService,
    }

    /** Where a thread that asks it can be held. */
    enum class At {
        /** A look for a key is over, and who looked has not heard yet what was found. */
        Looked,

        /** A key is used that encrypts nothing. */
        Broken,

        /** A key is being made: the one before is gone, and the new one is not there yet. */
        Makes,
    }

    /** Called by each thread that comes to one of these, which goes on once this returns. */
    @Volatile
    var comesTo: (At) -> Unit = {}

    /** What there is, by its name. */
    val keys: MutableMap<String, SecretKey> = ConcurrentHashMap()

    /** How each was asked to be, by its name. */
    val specs: MutableMap<String, KeyGenParameterSpec> = ConcurrentHashMap()

    /** Whether the user unlocked the phone just now. A key that wants that works only then. */
    @Volatile
    var isUnlocked = true

    private val everMade = AtomicInteger()

    /** How many keys were made. */
    val made: Int get() = everMade.get()

    /** The questions that it does not answer as it should, counted from when it [goes], and why. */
    @Volatile
    private var isAwayAt = IntRange.EMPTY

    @Volatile
    private var away = Away.NotReached
    private val asked = AtomicInteger()

    /** Is away for so many [times], [after] it has answered some questions as it should. */
    fun goes(
        how: Away,
        after: Int = 0,
        times: Int = ALWAYS,
    ) {
        away = how
        isAwayAt = after..<after + times
        asked.set(0)
    }

    fun isBack() = goes(Away.NotReached, times = 0)

    /** Asks it something, and says whether that reached it. */
    private fun isReached(): Boolean {
        val isAway = asked.getAndIncrement() in isAwayAt
        if (isAway && away == Away.NoService) throw withoutService()
        return !isAway
    }

    /** By Android's source. Its later versions look for this themselves and say so. */
    private fun withoutService() =
        if (Build.VERSION.SDK_INT < VANILLA_ICE_CREAM) {
            NullPointerException()
        } else {
            IllegalStateException("Could not connect to Keystore service.")
        }

    /** From now on the key of this [name] encrypts nothing, though it is found. */
    fun breaks(name: String) {
        keys[name] = Broken()
    }

    /**
     * From now on Android says of the key of this [name] that it will never work again, as after the
     * phone's screen lock was taken away. It does so as the key is used, or already [atTheLook] for it.
     */
    fun invalidates(
        name: String,
        atTheLook: Boolean = false,
    ) {
        keys[name] = Invalid(atTheLook)
    }

    private fun find(name: String): SecretKey? {
        val found = if (isReached()) keys[name] else null
        comesTo(At.Looked)
        if ((found as? Invalid)?.atTheLook == true) throw UnrecoverableKeyException()
        return found
    }

    private fun make(spec: KeyGenParameterSpec): SecretKey {
        val name = spec.keystoreAlias
        isReached()
        keys -= name
        comesTo(At.Makes)
        everMade.incrementAndGet()
        val key = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        specs[name] = spec
        return Kept(key, spec.isUserAuthenticationRequired).also { keys[name] = it }
    }

    /** To use it asks the Keystore too. */
    private inner class Kept(
        private val key: SecretKey,
        private val wantsUnlock: Boolean,
    ) : SecretKey by key {
        override fun getEncoded(): ByteArray {
            isReached()
            if (wantsUnlock && !isUnlocked) throw UserNotAuthenticatedException()
            return key.encoded
        }
    }

    private inner class Broken(
        private val key: SecretKey = SecretKeySpec(ByteArray(1), "AES"),
    ) : SecretKey by key {
        override fun getEncoded(): ByteArray {
            comesTo(At.Broken)
            return key.encoded
        }
    }

    private class Invalid(
        val atTheLook: Boolean,
        private val key: SecretKey = SecretKeySpec(ByteArray(1), "AES"),
    ) : SecretKey by key {
        override fun getEncoded(): ByteArray = throw KeyPermanentlyInvalidatedException()
    }

    /** Has the app find this one by the name of Android's own as long as [does] takes. */
    fun <T> isThere(does: () -> T): T {
        val provider = ItsProvider()
        Security.addProvider(provider)
        try {
            return does()
        } finally {
            Security.removeProvider(provider.name)
        }
    }

    private inner class ItsProvider : Provider(AndroidKeySafe.STORE, 1.0, "for tests") {
        init {
            offers("KeyStore", AndroidKeySafe.STORE) { Store() }
            offers("KeyGenerator", "AES") { Generator() }
        }

        private fun offers(
            kind: String,
            name: String,
            gives: () -> Any,
        ) = putService(
            object : Service(this, kind, name, "made up", null, null) {
                override fun newInstance(parameter: Any?): Any = gives()
            },
        )
    }

    private inner class Generator : KeyGeneratorSpi() {
        private lateinit var spec: KeyGenParameterSpec

        override fun engineInit(
            params: AlgorithmParameterSpec,
            random: SecureRandom?,
        ) {
            spec = params as KeyGenParameterSpec
        }

        override fun engineGenerateKey(): SecretKey = make(spec)

        override fun engineInit(random: SecureRandom?) = error(NOT_HERE)

        override fun engineInit(
            size: Int,
            random: SecureRandom?,
        ) = error(NOT_HERE)
    }

    private inner class Store : KeyStoreSpi() {
        override fun engineLoad(
            stream: InputStream?,
            password: CharArray?,
        ) = Unit

        override fun engineGetKey(
            alias: String,
            password: CharArray?,
        ): Key? = find(alias)

        /** The push library asks for its key so. */
        override fun engineGetEntry(
            alias: String,
            parameter: KeyStore.ProtectionParameter?,
        ): KeyStore.Entry? = find(alias)?.let(KeyStore::SecretKeyEntry)

        override fun engineAliases(): Enumeration<String> = Collections.enumeration(keys.keys)

        override fun engineContainsAlias(alias: String): Boolean = alias in keys

        override fun engineSize(): Int = keys.size

        override fun engineIsKeyEntry(alias: String): Boolean = alias in keys

        override fun engineDeleteEntry(alias: String) = error(NOT_HERE)

        override fun engineGetCertificateChain(alias: String): Array<Certificate> = error(NOT_HERE)

        override fun engineGetCertificate(alias: String): Certificate = error(NOT_HERE)

        override fun engineGetCreationDate(alias: String): Date = error(NOT_HERE)

        override fun engineIsCertificateEntry(alias: String): Boolean = error(NOT_HERE)

        override fun engineGetCertificateAlias(certificate: Certificate): String = error(NOT_HERE)

        override fun engineSetKeyEntry(
            alias: String,
            key: Key,
            password: CharArray?,
            chain: Array<Certificate>?,
        ) = error(NOT_HERE)

        override fun engineSetKeyEntry(
            alias: String,
            key: ByteArray,
            chain: Array<Certificate>?,
        ) = error(NOT_HERE)

        override fun engineSetCertificateEntry(
            alias: String,
            certificate: Certificate,
        ) = error(NOT_HERE)

        override fun engineStore(
            stream: OutputStream?,
            password: CharArray?,
        ) = error(NOT_HERE)
    }

    companion object {
        /** More often than any test asks. */
        const val ALWAYS = 1_000

        private const val NOT_HERE = "the app asks the Keystore for none of this"
    }
}

/**
 * Has the app take this for Android [version] as long as [does] takes. The tests have one Android alone,
 * and nothing else in it changes.
 */
internal fun <T> onAndroid(
    version: Int,
    does: () -> T,
): T {
    val own = Build.VERSION.SDK_INT
    isOfVersion(version)
    try {
        return does()
    } finally {
        isOfVersion(own)
    }
}

private fun isOfVersion(number: Int) =
    ReflectionHelpers.setStaticField(Build.VERSION::class.java, "SDK_INT", number)
