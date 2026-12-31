package dev.kauneckas.swarmed.hosts

import android.security.keystore.KeyInfo
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import dev.kauneckas.swarmed.page.allFiles
import dev.kauneckas.swarmed.rust.KeyRead
import dev.kauneckas.swarmed.rust.Rust
import kotlinx.coroutines.flow.first
import org.junit.After
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.KeyStore
import java.util.Base64
import javax.crypto.SecretKey
import javax.crypto.SecretKeyFactory

/** That a phone's key is only in the folder that no backup takes, and only encrypted. */
@RunWith(AndroidJUnit4::class)
class KeysOnAndroidTest {
    private val app =
        InstrumentationRegistry.getInstrumentation().targetContext.applicationContext as SwarmedApp

    private val own = HostsOfATest(app)
    private val folder = own.folder

    @After
    fun tearDown() = own.end()

    @Test
    fun the_key_of_a_paired_host_is_nowhere_but_encrypted_and_opens_after_a_new_start() =
        soon {
            val rust = NotesKeys(app.loadedRust())
            val attempt = (own.start(rust).ready(CodeOfNobody(rust)) as Ready.Go).attempt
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
            val again = NotesKeys(app.loadedRust())
            val shown = own.start(again).shown.first { it !is Shown.Loading }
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
        safe().seal(ByteArray(32), NOBODY.bytes())
        val store = KeyStore.getInstance(AndroidKeySafe.STORE).apply { load(null) }
        val key = store.getKey(AndroidKeySafe.Key.Hosts.alias, null) as SecretKey
        assertNull(key.encoded)
        val factory = SecretKeyFactory.getInstance(key.algorithm, AndroidKeySafe.STORE)
        val says = factory.getKeySpec(key, KeyInfo::class.java) as KeyInfo
        assertFalse(says.isUserAuthenticationRequired)
        assertEquals(256, says.keySize)
    }

    @Test
    fun what_was_encrypted_for_one_host_opens_for_no_other_and_only_whole() {
        val secret = ByteArray(32) { it.toByte() }
        val sealed = checkNotNull(safe().seal(secret, NOBODY.bytes()))
        assertArrayEquals(secret, safe().open(sealed, NOBODY.bytes()))
        assertNull(safe().open(sealed, ByteArray(32)))
        assertNull(safe().open(sealed.copyOf(sealed.size - 1), NOBODY.bytes()))
        assertNull(safe().open(ByteArray(0), NOBODY.bytes()))
        val twice = checkNotNull(safe().seal(secret, NOBODY.bytes()))
        assertFalse("no two look alike", sealed.contentEquals(twice))
    }

    /**
     * As on Android 10 and 11, which cannot say whether there is no key. The key is gone for real here,
     * since no test can have the Keystore not answer.
     */
    @Test
    fun without_a_key_none_is_made_where_that_is_not_certain_and_one_that_is_there_is_used() {
        val hosts = File(app.noBackupFilesDir, "hosts").list().orEmpty().toList()
        assertEquals("this deletes a key that no pairing may need", emptyList<String>(), hosts)
        val alias = AndroidKeySafe.Key.Hosts.alias
        val store = KeyStore.getInstance(AndroidKeySafe.STORE).apply { load(null) }
        val safe = AndroidKeySafe(AndroidKeySafe.Key.Hosts, missingIsCertain = false)
        val secret = ByteArray(32) { it.toByte() }
        store.deleteEntry(alias)
        assertSame(Sealed.KeyNotFound, safe.sealWithKept(secret, NOBODY.bytes()))
        assertFalse("none was made", store.containsAlias(alias))

        val first = checkNotNull(safe.seal(secret, NOBODY.bytes()))
        val made = store.getCreationDate(alias)
        val second = safe.sealWithKept(secret, NOBODY.bytes()) as Sealed.With
        assertEquals("the same key", made, store.getCreationDate(alias))
        for (sealed in listOf(first, second.bytes)) {
            assertArrayEquals(secret, safe.open(sealed, NOBODY.bytes()))
        }
    }

    private fun safe() = AndroidKeySafe(AndroidKeySafe.Key.Hosts)

    /** Every file of the app's that has [secret] in it, in one form or another. */
    private fun holding(secret: ByteArray): List<File> {
        val forms = formsOf(secret).map { it.toString(Charsets.ISO_8859_1) }
        val files = app.allFiles()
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
}
