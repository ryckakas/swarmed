package dev.kauneckas.swarmed.page

import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.InetAddress
import java.net.ServerSocket
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/**
 * Listens on the device itself, where nobody else calls, and notes that somebody did. It answers
 * nothing. What a call was for does not matter: a page that is shut in reaches nobody at all.
 */
class Listener : AutoCloseable {
    private val here = InetAddress.getByName("127.0.0.1")
    private val calls = ServerSocket(0, 1, here)
    private val packets = DatagramSocket(0, here)
    private val called = AtomicBoolean()

    /** Where it listens by TCP. */
    val at = "127.0.0.1:${calls.localPort}"

    /** Where it listens by UDP. */
    val udp = "127.0.0.1:${packets.localPort}"

    val heard: Boolean get() = called.get()

    init {
        notes {
            calls.accept().close()
            // Whoever then tries again is refused at once. One that waited here for ever would take a
            // place among the few that WebView asks for at a time, and hold up what comes after it.
            calls.close()
        }
        notes { packets.receive(DatagramPacket(ByteArray(1), 1)) }
    }

    /** Notes that [call] came to its end, which it does not if the socket is closed before. */
    private fun notes(call: () -> Unit) {
        thread(isDaemon = true) { if (runCatching(call).isSuccess) called.set(true) }
    }

    override fun close() {
        calls.close()
        packets.close()
    }
}
