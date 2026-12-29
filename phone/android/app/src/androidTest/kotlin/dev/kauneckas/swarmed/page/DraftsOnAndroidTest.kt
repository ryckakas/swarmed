package dev.kauneckas.swarmed.page

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Log
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.hosts.AndroidKeySafe
import dev.kauneckas.swarmed.hosts.AndroidKeySafe.Key
import dev.kauneckas.swarmed.hosts.HostId
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import java.io.File
import java.security.KeyStore
import java.util.Base64
import javax.crypto.KeyGenerator

/** What the user typed and has not sent: that nobody can read it on the phone, and when it goes. */
@RunWith(AndroidJUnit4::class)
class DraftsOnAndroidTest : ShowsThePage() {
    private val one = HostId(ByteArray(32) { (it + 1).toByte() })
    private val other = HostId(ByteArray(32) { (it + 101).toByte() })
    private val words = mark()
    private val place = "1/message/${mark()}"

    @Test
    fun it_is_back_after_a_new_start_and_nothing_of_it_can_be_read_on_the_disk_or_in_the_log() {
        val kept = mark()
        val logged = mark()
        showPage(one)
        assertNull(given())
        types(words)
        assertNothingToRead("while its page is there")
        web.says("localStorage.setItem('kept', '$kept')")
        until("the search finds what is there") { app.holding(kept).isNotEmpty() }
        rule.scenario.moveToState(Lifecycle.State.CREATED)
        assertNothingToRead("while the app is behind another")
        rule.scenario.moveToState(Lifecycle.State.RESUMED)

        startsAnew()
        showPage(other)
        assertNull("another host's page", given())
        showPage(one)
        assertEquals(mapOf(place to words), given())
        assertNothingToRead("after a new start")

        Log.i("a test", logged)
        val log = logWith(words, place, logged)
        assertTrue("the search finds what is in the log", log.any { logged in it })
        assertEquals(emptyList<String>(), log.filter { words in it || place in it })
    }

    @Test
    fun the_search_finds_a_text_in_each_form_it_could_have() {
        val file = File(app.noBackupFilesDir, "in-between")
        try {
            for ((name, form) in formsOf(words)) {
                file.writeBytes(form)
                assertEquals(name, listOf(file), app.holding(words))
            }
        } finally {
            file.delete()
        }
    }

    /** Both say the same to the app. */
    @Test
    fun once_it_was_sent_or_cleared_no_file_is_left_nor_once_its_host_is_forgotten() {
        showPage(one)
        types(words)
        says("""{ type: "draft", place: "$place" }""")
        until("the file is gone") { files().isEmpty() }

        types(words)
        forgetsHost(one)
        assertEquals(emptyList<File>(), files())
        startsAnew()
        showPage(one)
        assertNull("paired anew", given())
    }

    @Test
    fun without_its_key_it_is_lost_and_what_hosts_know_the_phone_by_still_opens() {
        val secret = ByteArray(32) { it.toByte() }
        val sealed = checkNotNull(AndroidKeySafe(Key.Hosts).seal(secret, one.bytes()))
        showPage(one)
        types(words)
        keys().deleteEntry(Key.Drafts.alias)

        startsAnew()
        showPage(one)
        assertNull(given())
        val disk = shown.page.ui.drafts.disk
        assertTrue(disk.isLost.value)
        assertArrayEquals(secret, AndroidKeySafe(Key.Hosts).open(sealed, one.bytes()))

        types("$words anew")
        startsAnew()
        showPage(one)
        assertEquals("with another key", mapOf(place to "$words anew"), given())
    }

    @Test
    fun a_key_that_does_not_encrypt_is_replaced_once_in_a_start() {
        val safe = AndroidKeySafe(Key.Drafts)
        breaks(Key.Drafts)
        val sealed = checkNotNull(safe.seal(words.toByteArray(), one.bytes()))
        assertArrayEquals(words.toByteArray(), safe.open(sealed, one.bytes()))
        breaks(Key.Drafts)
        assertNull(safe.seal(words.toByteArray(), one.bytes()))
        assertNotNull(AndroidKeySafe(Key.Drafts).seal(words.toByteArray(), one.bytes()))
    }

    /** As one key is for all of them. */
    @Test
    fun once_a_key_was_replaced_the_file_of_another_host_says_that_it_has_to_be_written_again() {
        val safe = AndroidKeySafe(Key.Drafts)
        val folders = File(app.noBackupFilesDir, "hosts-with-a-text")
        val texts = listOf(Draft(place, words, changedAt = 1))
        try {
            val (its, others) =
                listOf(one, other).map {
                    val folder = File(folders, PageFiles.nameOf(it)).apply { mkdirs() }
                    DraftsFile(folder, it, "a profile", safe)
                }
            // The first may be what makes the key, and is of none then.
            repeat(2) { assertTrue(its.put(texts)) }
            assertTrue(its.isOfThisKey)
            breaks(Key.Drafts)
            assertTrue(others.put(texts))
            assertFalse(its.isOfThisKey)
            assertNull(its.read())
            assertTrue(its.put(texts))
            assertTrue(its.isOfThisKey)
            assertEquals(words, its.read()?.single()?.text)
        } finally {
            folders.deleteRecursively()
        }
    }

    /** Another would make each pairing unreadable. */
    @Test
    fun that_of_the_hosts_is_never_replaced() {
        val hosts = File(app.noBackupFilesDir, "hosts").list().orEmpty().toList()
        assertEquals("this breaks a key that no pairing may need", emptyList<String>(), hosts)
        try {
            breaks(Key.Hosts)
            val before = keys().getCreationDate(Key.Hosts.alias)
            repeat(2) { assertNull(AndroidKeySafe(Key.Hosts).seal(ByteArray(32), one.bytes())) }
            assertEquals(before, keys().getCreationDate(Key.Hosts.alias))
        } finally {
            keys().deleteEntry(Key.Hosts.alias)
        }
    }

    /** The page has this [text] at the place, and the disk has it by the end. */
    private fun types(text: String) {
        says("""{ type: "drafts" }""")
        val before = files().map { it.lastModified() to it.length() }
        says("""{ type: "draft", place: "$place", text: "$text" }""")
        until("it is on the disk") {
            files().isNotEmpty() && files().map { it.lastModified() to it.length() } != before
        }
    }

    private fun says(message: String) = web.says("say($message)")

    /** What the page was given with the app's first word, or null for nothing. */
    private fun given(): Map<String, String>? {
        val hello = JSONObject(web.says("JSON.stringify(told[0])"))
        val drafts = hello.optJSONArray("drafts") ?: return null
        return List(drafts.length(), drafts::getJSONObject)
            .associate { it.getString("place") to it.getString("text") }
    }

    /** The files with what was typed, of whichever host. */
    private fun files(): List<File> = app.allFiles().filter { it.name.startsWith("drafts-") }

    private fun assertNothingToRead(whenever: String) {
        assertFalse("there is something: $whenever", files().isEmpty())
        for (secret in listOf(words, place)) {
            assertEquals(whenever, emptyList<File>(), app.holding(secret))
        }
    }

    /** [text] in the middle of another one, in each form that a file could have it in, by name. */
    private fun formsOf(text: String): Map<String, ByteArray> {
        val charsets = listOf(Charsets.UTF_8, Charsets.UTF_16LE, Charsets.UTF_16BE)
        val starts = listOf("", "a", "ab", "abc")
        val plain =
            charsets.flatMap { charset ->
                starts.map { "$charset after '$it'" to "$it$text, and".toByteArray(charset) }
            }
        val encoded =
            plain.map { (name, form) ->
                "$name, Base64" to
                    Base64.getEncoder().encode(form)
            }
        return (plain + encoded).toMap()
    }

    private fun keys() = KeyStore.getInstance(AndroidKeySafe.STORE).apply { load(null) }

    /** Puts a key in the place of [key] that is of another kind, and so encrypts nothing of the app's. */
    private fun breaks(key: Key) {
        val spec =
            KeyGenParameterSpec
                .Builder(key.alias, KeyProperties.PURPOSE_ENCRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_CBC)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_PKCS7)
                .build()
        KeyGenerator
            .getInstance(KeyProperties.KEY_ALGORITHM_AES, AndroidKeySafe.STORE)
            .apply { init(spec) }
            .generateKey()
    }
}
