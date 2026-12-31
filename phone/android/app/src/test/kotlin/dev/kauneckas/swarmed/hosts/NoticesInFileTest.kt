package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.notices.HostHas
import dev.kauneckas.swarmed.notices.Instance
import dev.kauneckas.swarmed.notices.KeptNotices
import dev.kauneckas.swarmed.notices.LastTold
import dev.kauneckas.swarmed.notices.Place
import dev.kauneckas.swarmed.notices.PushAddress
import dev.kauneckas.swarmed.notices.Refused
import dev.kauneckas.swarmed.rust.Wait
import dev.kauneckas.swarmed.rust.WaitingKind
import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner

/** What a host's file has for its notices, from one version of the app to another. */
@RunWith(RobolectricTestRunner::class)
class NoticesInFileTest {
    private val instance = Instance("one", "a key")
    private val address = PushAddress("an address", "for it", "a secret")
    private val sealed = "sealed".toByteArray()

    /** One that has each field, in a way that none has by itself. */
    private val whole =
        KeptNotices(
            isOn = true,
            place =
                Place(
                    instance,
                    address,
                    HostHas.Yes,
                    toldOff = setOf(WaitingKind.Finished),
                    refused = Refused(setOf(WaitingKind.NeedsYou), "1.2"),
                    isSpent = true,
                ),
            left = listOf(Instance("two", "another"), Instance("three", "a key")),
            isOffThere = true,
            told =
                LastTold(
                    number = 1_790_000_000_123,
                    start = 41,
                    waits =
                        WaitingKind.entries
                            .mapIndexed { at, kind -> Wait(at + 5L, kind, 1_790_000_000_000L + at) }
                            .toSet(),
                ),
        )

    private fun read(text: String?): KeptNotices =
        noticesIn(text) { bytes, of ->
            address.takeIf { bytes.contentEquals(sealed) && of.name == instance.name }
        }

    /** Everything in it, to compare two by. */
    private fun KeptNotices.all(): List<Any?> =
        listOf(
            listOf(isOn, isOffThere, isGone, told),
            left.map { it.name to it.signer },
            place?.let { listOf(it.instance.name, it.instance.signer, it.hostHas, it.toldOff) },
            place?.address?.let { listOf(it.address, it.key, it.secret) },
            place?.refused?.let { it.off to it.version },
            place?.isSpent,
        )

    @Test
    fun `what is written is what is read, whatever of it there is`() {
        val place = checkNotNull(whole.place)
        val all =
            listOf(
                whole,
                KeptNotices(),
                KeptNotices(isOn = true),
                whole.with(place = Place(instance)),
                whole.with(told = LastTold(number = 0, start = 0, waits = emptySet())),
                whole.with(place = place.taken(emptySet())),
                whole.with(place = place.beingTold()),
            ) + HostHas.entries.map { whole.with(place = Place(instance, address, it)) }
        for (one in all) {
            val bytes = sealed.takeIf { one.place?.address != null }
            assertEquals(one.all(), read(one.writtenOver(null, bytes)).all())
            val over = one.writtenOver(whole.writtenOver(null, sealed), bytes)
            assertEquals("over another", one.all(), read(over).all())
        }
        assertNull("nothing is nothing", KeptNotices().writtenOver(null, null))
        assertNull(KeptNotices().writtenOver(whole.writtenOver(null, sealed), null))
    }

    @Test
    fun `a later version finds what this one does not know`() {
        val text = """{"on":true,"later":{"a":1}}"""
        val written = JSONObject(checkNotNull(whole.writtenOver(text, sealed)))
        assertEquals(1, written.getJSONObject("later").getInt("a"))
        assertEquals(whole.all(), read("$written").all())
        assertEquals("""{"later":{"a":1}}""", KeptNotices().writtenOver(text, null))
    }

    @Test
    fun `a word of a later version is taken for what does no harm`() {
        val instance = """"instance":{"name":"one","signer":"a key"}"""
        val kept =
            read(
                """
                {"on":true,$instance,"host_has":"in another way","told_off":["finished","later"],
                "refused":{"off":["later"],"version":"9"},
                "waits":[{"session":1,"kind":"later","since":2},
                {"session":3,"kind":"failed","since":4}]}
                """.trimIndent(),
            )
        val place = checkNotNull(kept.place)
        assertEquals("the host may have it", HostHas.Perhaps, place.hostHas)
        assertNull("nobody knows what it was told", place.toldOff)
        assertNull("it is told once more", place.refused)
        assertEquals(setOf(Wait(3, WaitingKind.Failed, 4)), kept.told.waits)
        assertTrue(kept.isOn)
    }

    @Test
    fun `an address that cannot be opened is over, and its instance is still known`() {
        val text =
            checkNotNull(whole.with(place = Place(instance, address)).writtenOver(null, sealed))
        val unread = noticesIn(text) { _, _ -> null }
        assertNull(unread.place?.address)
        assertEquals(true, unread.place?.isSpent)
        assertEquals("one", unread.place?.instance?.name)

        val none = checkNotNull(whole.with(place = Place(instance)).writtenOver(null, null))
        assertEquals("there was none yet", false, read(none).place?.isSpent)
    }

    @Test
    fun `what cannot be read counts as nothing`() {
        val broken =
            listOf(
                """{"on":true,"instance":{"name":"one"}}""",
                """{"on":true,"left":[1]}""",
                """{"on":true,"waits":[{"kind":"failed"}]}""",
                """{"instance":{"name":"one","signer":"k"},"address":"&&&"}""",
                "{",
                "",
            )
        for (text in broken + null) assertEquals(text, KeptNotices().all(), read(text).all())
    }

    @Test
    fun `of a host that is gone only what the push service has to hear is left`() {
        val gone = read(nothingButLeft(whole.writtenOver("""{"later":1}""", sealed)))
        val names = listOf("two" to "another", "three" to "a key", "one" to "a key")
        assertEquals(names, gone.left.map { it.name to it.signer })
        assertEquals(KeptNotices(left = gone.left).all(), gone.all())
        val text = nothingButLeft(whole.writtenOver("""{"later":1}""", sealed))
        assertEquals(setOf("left"), JSONObject(checkNotNull(text)).keys().asSequence().toSet())
        assertFalse(isNothingLeft(text))
        assertNull(nothingButLeft(KeptNotices(isOn = true).writtenOver(null, null)))
        assertTrue(isNothingLeft(null))
    }

    @Test
    fun `none of its texts has anything of it`() {
        val all = listOf<Any?>(whole, whole.place, whole.left, address, instance)
        for (text in all.map { "$it" }) {
            for (word in listOf("one", "two", "a key", "an address", "for it", "a secret")) {
                assertFalse("$text has $word", word in text)
            }
        }
        assertNotNull(whole.writtenOver(null, sealed))
    }
}
