package dev.kauneckas.swarmed.hosts

import android.security.keystore.KeyInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.Wanted
import dev.kauneckas.swarmed.rust.Code
import dev.kauneckas.swarmed.rust.HostRead
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.Rust
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.filterNotNull
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.KeyStore
import java.util.Base64
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory
import kotlin.time.Duration.Companion.seconds

/** That a phone's key is only in the folder that no backup takes, and only encrypted. */
@RunWith(AndroidJUnit4::class)
class KeysOnAndroidTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp

    /** Beside the app's own, which a test leaves alone. */
    private val folder = File(app.noBackupFilesDir, "hosts-of-a-test")
    private val scope = CoroutineScope(SupervisorJob())

    private val nobody = HostId(ByteArray(32) { if (it == 0) 0x58 else 0x66 })

    @After
    fun tearDown() {
        scope.cancel()
        folder.deleteRecursively()
    }

    @Test
    fun the_key_of_a_paired_host_is_nowhere_but_encrypted_and_opens_after_a_new_start() =
        soon {
            val rust = NotesKeys(rust())
            val attempt = (hosts(rust).ready(CodeOfNobody(rust)) as Ready.Go).attempt
            val key = rust.keys.single()
            assertEquals("while it is asked", emptyList<File>(), holding(key))

            assertTrue(attempt.paired() is Saved.Yes)
            assertEquals("once it is paired", emptyList<File>(), holding(key))
            attempt.phone.close()

            val sealed = checkNotNull(HostFiles(folder).read().single().key)
            val places = holding(sealed)
            assertEquals("the search finds what is there", 1, places.size)
            assertTrue(places.single().startsWith(app.noBackupFilesDir))

            // Nothing of the first is left in it but the files and the Keystore.
            val again = NotesKeys(rust())
            val shown = hosts(again).shown.first { it !is Shown.Loading }
            assertTrue("$shown", shown is Shown.OnHost)
            assertArrayEquals(key, again.keys.single())
        }

    @Test
    fun the_search_finds_a_key_in_each_form_it_could_have() {
        val key = ByteArray(32) { (it * 37 + 200).toByte() }
        folder.mkdirs()
        for (form in formsOf(key)) {
            val file = File(folder, "in-between").apply { writeBytes("a".toByteArray() + form) }
            assertEquals(listOf(file), holding(key))
            file.delete()
        }
    }

    @Test
    fun the_keystore_gives_nobody_its_key_and_asks_for_no_unlock() {
        AndroidKeySafe().seal(ByteArray(32), nobody)
        val store = KeyStore.getInstance(AndroidKeySafe.STORE).apply { load(null) }
        val key = store.getKey(AndroidKeySafe.ALIAS, null) as SecretKey
        assertNull(key.encoded)
        val factory = SecretKeyFactory.getInstance(key.algorithm, AndroidKeySafe.STORE)
        val says = factory.getKeySpec(key, KeyInfo::class.java) as KeyInfo
        assertFalse(says.isUserAuthenticationRequired)
        assertEquals(256, says.keySize)
    }

    @Test
    fun what_was_encrypted_for_one_host_opens_for_no_other_and_only_whole() {
        val secret = ByteArray(32) { it.toByte() }
        val sealed = checkNotNull(AndroidKeySafe().seal(secret, nobody))
        assertArrayEquals(secret, AndroidKeySafe().open(sealed, nobody))
        assertNull(AndroidKeySafe().open(sealed, HostId(ByteArray(32))))
        assertNull(AndroidKeySafe().open(sealed.copyOf(sealed.size - 1), nobody))
        assertNull(AndroidKeySafe().open(ByteArray(0), nobody))
        val twice = checkNotNull(AndroidKeySafe().seal(secret, nobody))
        assertFalse("no two look alike", sealed.contentEquals(twice))
    }

    private fun hosts(rust: Rust): Hosts =
        KeptHosts(
            directory = folder,
            phones = Phones(rust, AndroidKeySafe(), "0.1.0"),
            clock = System::currentTimeMillis,
            scope = scope,
            wanted = MutableStateFlow(Wanted(isUp = true)),
        )

    /** Every file of the app's that has [secret] in it, in one form or another. */
    private fun holding(secret: ByteArray): List<File> {
        val forms = formsOf(secret).map { it.toString(Charsets.ISO_8859_1) }
        val folders =
            listOfNotNull(
                app.dataDir,
                app.createDeviceProtectedStorageContext().dataDir,
                app.getExternalFilesDir(null)?.parentFile,
            )
        val files = folders.flatMap { it.walk().filter(File::isFile) }.distinct()
        assertTrue("it looks at some", files.isNotEmpty())
        return files.filter { file ->
            val held = file.readText(Charsets.ISO_8859_1)
            forms.any { it in held }
        }
    }

    private fun formsOf(secret: ByteArray): List<ByteArray> {
        val hex = secret.joinToString("") { "%02x".format(it) }
        val base64 = Base64.getEncoder().withoutPadding()
        val forUrls = Base64.getUrlEncoder().withoutPadding()
        val texts =
            listOf(
                hex,
                hex.uppercase(),
                base64.encodeToString(secret),
                forUrls.encodeToString(secret),
                // As JSON may write it.
                base64.encodeToString(secret).replace("/", "\\/"),
            )
        return texts.map(String::toByteArray) + secret
    }

    /** Rust itself, with a note of each key that is made or opened. */
    private class NotesKeys(
        private val rust: Rust,
    ) : Rust by rust {
        val keys = mutableListOf<ByteArray>()

        override fun newKey(): KeyRead = rust.newKey().also(::note)

        override fun key(bytes: ByteArray): KeyRead = rust.key(bytes).also(::note)

        private fun note(read: KeyRead) {
            keys += (read as KeyRead.Key).key.bytes()
        }
    }

    /** A code of a host that nobody is, at a relay where nothing listens. */
    private inner class CodeOfNobody(
        rust: Rust,
    ) : Code() {
        override val host =
            (rust.host(nobody.bytes(), listOf("https://127.0.0.1:1/")) as HostRead.Found).host
    }

    private suspend fun rust(): Rust = (app.rust.filterNotNull().first() as Loaded.Ready).rust

    private fun soon(test: suspend CoroutineScope.() -> Unit) =
        runBlocking { withTimeout(60.seconds, test) }
}
