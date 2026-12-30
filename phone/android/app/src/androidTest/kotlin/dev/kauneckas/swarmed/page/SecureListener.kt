package dev.kauneckas.swarmed.page

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.net.InetAddress
import java.net.Socket
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.MessageDigest
import java.security.Principal
import java.security.PrivateKey
import java.security.cert.X509Certificate
import java.util.Base64
import java.util.Collections
import java.util.concurrent.atomic.AtomicInteger
import javax.net.ssl.KeyManager
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLEngine
import javax.net.ssl.X509ExtendedKeyManager
import kotlin.concurrent.thread

/**
 * A server on the device itself that an MCP app of these tests declares, and so may reach: it answers
 * by `https:` and `wss:`, and notes what it was asked. Everybody there has the same, whatever the path,
 * but for [REDIRECTS] and [STREAMS].
 *
 * It is found by a name below [NAME], since the app opens no way to an address without one. No name
 * server knows that. `phone/device-test.sh` has WebView take it for the device itself, by a flag that
 * only a test image goes by ([namesLeadHere]). Its certificate is its own, which [AcceptsTheTests] accepts.
 */
class SecureListener(
    name: String = "a",
) : AutoCloseable {
    private val socket =
        SSLContext
            .getInstance("TLS")
            .apply { init(arrayOf<KeyManager>(OwnKey), null, null) }
            .serverSocketFactory
            .createServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    private val busy = AtomicInteger()

    /** Its name and its port. */
    val at = "$name.$NAME:${socket.localPort}"

    /** The head of each request, in order. */
    val requests: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /** How many web sockets and answers without an end are open. */
    val open: Int get() = busy.get()

    /** Where [REDIRECTS] leads. */
    @Volatile
    var redirectsTo = ""

    init {
        OwnKey.isThere()
        beside {
            while (true) {
                val one = socket.accept()
                beside { one.use(::serves) }
            }
        }
    }

    /** Whatever goes wrong with one is its end, and shows as what a test then does not get. */
    private fun beside(does: () -> Unit) {
        thread(isDaemon = true) { runCatching(does) }
    }

    private fun serves(one: Socket) {
        while (true) answers(one, headFrom(one) ?: break)
    }

    /** Whatever [does] ends by, it is counted until then. */
    private fun isBusy(does: () -> Unit) {
        busy.incrementAndGet()
        try {
            does()
        } finally {
            busy.decrementAndGet()
        }
    }

    private fun headFrom(one: Socket): String? {
        val head = StringBuilder()
        while (!head.endsWith(END)) {
            val byte = one.getInputStream().read()
            if (byte < 0) return null
            head.append(byte.toChar())
        }
        return head.toString().also(requests::add)
    }

    private fun answers(
        one: Socket,
        head: String,
    ) {
        val path = head.substringAfter(' ').substringBefore(' ')
        val key = Regex("Sec-WebSocket-Key: (.*)", RegexOption.IGNORE_CASE).find(head)
        when {
            key != null -> {
                val accepted = "${key.groupValues[1].trim()}$OF_EVERY_SOCKET".toByteArray()
                val sha = MessageDigest.getInstance("SHA-1").digest(accepted)
                val accept = Base64.getEncoder().encodeToString(sha)
                val upgrade = "Upgrade: websocket\r\nConnection: Upgrade"
                one.says("101 Switching Protocols", "$upgrade\r\nSec-WebSocket-Accept: $accept")
                isBusy { one.getInputStream().skip(Long.MAX_VALUE) }
            }

            path == REDIRECTS -> {
                one.says("302 Found", "Location: $redirectsTo\r\nContent-Length: 0")
            }

            path == STREAMS -> {
                one.says("200 OK", "Content-Type: text/plain\r\nConnection: close")
                isBusy {
                    while (true) {
                        one.writes("more ")
                        Thread.sleep(OFTEN)
                    }
                }
            }

            else -> {
                one.says("200 OK", "Content-Type: text/plain\r\nContent-Length: ${HELLO.length}")
                one.writes(HELLO)
            }
        }
    }

    /** Each may be kept by whoever asks, and read by any page: so neither hides what the app does. */
    private fun Socket.says(
        status: String,
        headers: String,
    ) = writes("HTTP/1.1 $status\r\n$FOR_ALL\r\n$headers$END")

    private fun Socket.writes(text: String) =
        getOutputStream().run {
            write(text.toByteArray())
            flush()
        }

    override fun close() = socket.close()

    companion object {
        const val NAME = "reach.example"
        const val HELLO = "hello from the server"
        const val REDIRECTS = "/redirects"
        const val STREAMS = "/streams"

        /** Nothing of these tests stays on the device. The next server makes another key. */
        fun forgetsKey() = OwnKey.isForgotten()

        private const val END = "\r\n\r\n"
        private const val FOR_ALL =
            "Access-Control-Allow-Origin: *\r\nCache-Control: public, max-age=31536000"
        private const val OFTEN = 50L

        /** As the standard for web sockets has it. */
        private const val OF_EVERY_SOCKET = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
    }
}

/** A key that is made on the device for these tests, so that none is in the repository. */
private object OwnKey : X509ExtendedKeyManager() {
    private const val ALIAS = "of-the-device-tests"
    private const val STORE = "AndroidKeyStore"
    private val digests =
        arrayOf(
            KeyProperties.DIGEST_NONE,
            KeyProperties.DIGEST_SHA256,
            KeyProperties.DIGEST_SHA384,
            KeyProperties.DIGEST_SHA512,
        )
    private val store = KeyStore.getInstance(STORE).apply { load(null) }

    @Synchronized
    fun isThere() {
        if (store.containsAlias(ALIAS)) return
        val spec =
            KeyGenParameterSpec
                .Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
                .setDigests(*digests)
                .build()
        KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, STORE).run {
            initialize(spec)
            generateKeyPair()
        }
    }

    @Synchronized
    fun isForgotten() = store.deleteEntry(ALIAS)

    override fun chooseEngineServerAlias(
        type: String?,
        issuers: Array<out Principal>?,
        engine: SSLEngine?,
    ) = ALIAS

    override fun chooseServerAlias(
        type: String?,
        issuers: Array<out Principal>?,
        socket: Socket?,
    ) = ALIAS

    override fun getServerAliases(
        type: String?,
        issuers: Array<out Principal>?,
    ) = arrayOf(ALIAS)

    override fun chooseClientAlias(
        types: Array<out String>?,
        issuers: Array<out Principal>?,
        socket: Socket?,
    ): String? = null

    override fun getClientAliases(
        type: String?,
        issuers: Array<out Principal>?,
    ): Array<String>? = null

    override fun getCertificateChain(alias: String?): Array<X509Certificate> =
        arrayOf(store.getCertificate(ALIAS) as X509Certificate)

    override fun getPrivateKey(alias: String?) = store.getKey(ALIAS, null) as PrivateKey
}
