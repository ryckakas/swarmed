package dev.kauneckas.swarmed.hosts

import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import org.robolectric.util.ReflectionHelpers
import java.io.InputStream
import java.io.OutputStream
import java.security.Key
import java.security.KeyStoreSpi
import java.security.Provider
import java.security.SecureRandom
import java.security.Security
import java.security.cert.Certificate
import java.security.spec.AlgorithmParameterSpec
import java.util.Collections
import java.util.Date
import java.util.Enumeration
import javax.crypto.KeyGenerator
import javax.crypto.KeyGeneratorSpi
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

/**
 * Stands in for the Android Keystore, which the computer that runs the tests has not. It does what
 * Android 10 and 11 do by their source: a look for a key that does not reach the Keystore says that there
 * is none, and to make a key deletes the one of the same name first.
 */
internal class StandInKeystore {
    /** What there is, by its name. */
    val keys = mutableMapOf<String, SecretKey>()

    /** How many keys were made. */
    var made = 0
        private set

    /** How many of the next looks for a key do not reach it. */
    var notReached = 0

    /** From now on the key of this [name] encrypts nothing, though it is found. */
    fun breaks(name: String) {
        keys[name] = SecretKeySpec(ByteArray(1), "AES")
    }

    private fun find(name: String): SecretKey? {
        if (notReached == 0) return keys[name]
        notReached--
        return null
    }

    private fun make(name: String): SecretKey {
        keys -= name
        made++
        val key = KeyGenerator.getInstance("AES").apply { init(256) }.generateKey()
        return key.also { keys[name] = it }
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
        private lateinit var name: String

        override fun engineInit(
            params: AlgorithmParameterSpec,
            random: SecureRandom?,
        ) {
            name = (params as KeyGenParameterSpec).keystoreAlias
        }

        override fun engineGenerateKey(): SecretKey = make(name)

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

    private companion object {
        const val NOT_HERE = "the app asks the Keystore for none of this"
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
