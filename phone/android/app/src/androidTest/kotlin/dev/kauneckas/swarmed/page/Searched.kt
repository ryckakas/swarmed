package dev.kauneckas.swarmed.page

import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import java.io.File
import java.io.FileInputStream
import java.util.Base64
import java.util.UUID

/** A word that is nowhere else, to be searched for. */
fun mark() = "mark${UUID.randomUUID()}".replace("-", "")

/** Every file of the app's, wherever Android has a place for one. */
fun SwarmedApp.allFiles(): List<File> =
    listOfNotNull(
        dataDir,
        createDeviceProtectedStorageContext().dataDir,
        getExternalFilesDir(null)?.parentFile,
    ).flatMap { it.walk().filter(File::isFile) }.distinct()

/** Every file of the app's that has [mark] in it, in any way that a text may be written. */
fun SwarmedApp.holding(mark: String): List<File> {
    val forms = formsOf(mark).map { it.toString(Charsets.ISO_8859_1) }
    return allFiles().filter { file ->
        // WebView may just have done away with it.
        val held = runCatching { file.readText(Charsets.ISO_8859_1) }.getOrDefault("")
        forms.any { it in held }
    }
}

/** As UTF-8 and UTF-16, and each of them in Base64 too. */
fun formsOf(mark: String): List<ByteArray> {
    val plain = listOf(Charsets.UTF_8, Charsets.UTF_16LE, Charsets.UTF_16BE).map(mark::toByteArray)
    return plain + plain.flatMap(::inBase64)
}

/** What Base64 makes of [bytes] by where they begin in a longer text, but for what others share in. */
private fun inBase64(bytes: ByteArray): List<ByteArray> =
    (0..2).map { before ->
        val from = (before * 8 + 5) / 6
        val written = Base64.getEncoder().withoutPadding().encodeToString(ByteArray(before) + bytes)
        written.substring(from, (before + bytes.size) * 8 / 6).toByteArray()
    }

/**
 * The lines with one of these [marks] in the log of the whole device, since the page's renderer is a
 * process of its own. That log may be longer than an app has room for, so it is never held whole.
 */
fun logWith(vararg marks: String): List<String> {
    val shell = InstrumentationRegistry.getInstrumentation().uiAutomation
    return shell.executeShellCommand("logcat -d").use { log ->
        FileInputStream(log.fileDescriptor).bufferedReader().useLines { lines ->
            lines.filter { line -> marks.any { it in line } }.toList()
        }
    }
}
