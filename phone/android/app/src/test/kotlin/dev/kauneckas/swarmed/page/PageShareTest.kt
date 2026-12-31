package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.madeUpShares
import dev.kauneckas.swarmed.share.Drawn
import dev.kauneckas.swarmed.share.ImageDraws
import dev.kauneckas.swarmed.share.Others
import dev.kauneckas.swarmed.share.Shares
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import java.io.File

/** What a page hears of a share, and what becomes of that by what the page says. */
@OptIn(ExperimentalCoroutinesApi::class)
@RunWith(RobolectricTestRunner::class)
// Without the app's own start, which logs from another thread that Rust is not there.
@Config(application = android.app.Application::class)
class PageShareTest : StartsPages() {
    private val inUse = MutableStateFlow(true)
    private val safe = MadeUpSafe()

    /** How many images a decoder has got. */
    private var drawn = 0
    private var asItIsDrawn: () -> Unit = {}

    private inner class Sharing(
        private val test: TestScope,
        val shares: Shares,
        val app: Bridged,
        val folder: File,
        private val others: Others,
    ) {
        fun comes(
            text: String? = "Water the roses",
            images: Int = 0,
        ) {
            val its = List(images) { others.shares("image-$it", "picture $it".toByteArray()) }
            val coming = shares.comes(Shares.Came(text, its))
            // Images are read on threads of their own.
            while (!coming.isCompleted) {
                test.runCurrent()
                Thread.yield()
            }
            test.runCurrent()
        }

        /** A page that knows shares, and has its screens drawn. */
        fun opens(knows: Boolean = true): ScriptedPage =
            app.opens().apply {
                if (knows) says(KNOWS)
                says(LAYERS)
            }

        fun files() = folder.list().orEmpty().toList()

        fun becomes(does: () -> Unit) {
            does()
            test.runCurrent()
        }

        val waits get() = shares.waiting.value.first
    }

    private fun sharing(does: suspend TestScope.(Sharing) -> Unit) =
        started { ui ->
            val host = ScriptedUiHost(one)
            ui.follows(host)
            host.comes()
            runCurrent()
            val beside = StandardTestDispatcher(testScheduler)
            val folder = temporary.newFolder("share-of-a-test")
            val draws =
                ImageDraws {
                    drawn++
                    asItIsDrawn()
                    if (String(it) == "picture 1") Drawn.Unread else Drawn.Anew(it)
                }
            val shares = madeUpShares(beside, inUse, folder, draws, safe)
            val app = Bridged(this, ui.opens(), ui.ui, copies = beside, shares = shares)
            does(Sharing(this, shares, app, folder, Others(temporary.newFolder("others"))))
        }

    private fun ScriptedPage.shares() =
        log
            .filter { "share" in it.getString("type") }
            .map { "${it["type"]} ${it["share"]}" }

    private fun ScriptedPage.of(
        what: String,
        share: Long = 1,
    ) = says("""{"type":"share-$what","share":$share}""")

    private fun ScriptedPage.words() =
        told("share-content").last().getJSONArray("images").let { all ->
            List(all.length()) { all.getString(it).removePrefix("/share/") }
        }

    @Test
    fun `a page hears of what kind a share is, and what is in it once the user chose a place`() =
        sharing { its ->
            its.comes(images = 2)
            val page = its.opens()
            val told = page.told("share").single().plain()
            val kind =
                mapOf(
                    "type" to "share",
                    "share" to 1L,
                    "text" to true,
                    "images" to 2L,
                    "again" to false,
                )
            assertEquals(kind, told)
            assertTrue(page.log.none { "roses" in "$it" })
            assertEquals("no file was looked into", 0, drawn)
            assertNull(its.shares.placing.now.value)

            page.of("take")
            val content = page.told("share-content").single()
            assertEquals("Water the roses", content["text"])
            assertEquals(1L, its.shares.placing.now.value)
            assertTrue("it may be somewhere from now on", its.waits?.isAgain == true)
            assertEquals(0, drawn)
            val (first, second) = page.words()
            assertEquals("picture 0", String((page.calls.images.image(first) as Drawn.Anew).jpeg))
            assertEquals(Drawn.Unread, page.calls.images.image(second))
            assertNull("each once", page.calls.images.image(first))
            assertEquals(2, drawn)

            page.of("placed")
            assertNull(its.waits)
            assertNull(its.shares.placing.now.value)
            assertEquals(emptyList<String>(), its.files())
            assertEquals(listOf("share 1", "share-content 1"), page.shares())
        }

    @Test
    fun `one that has no text says so, and one that comes later is told as well`() =
        sharing { its ->
            val page = its.opens()
            assertEquals(emptyList<String>(), page.shares())
            its.comes(text = null, images = 1)
            assertEquals(false, page.told("share").single()["text"])
            page.of("take")
            assertTrue(!page.told("share-content").single().has("text"))
        }

    @Test
    fun `a page of an older host hears nothing, and the app knows that it is one`() =
        sharing { its ->
            its.comes()
            val page = its.app.opens()
            assertNull("it has not said yet", its.app.share.knows.value)
            page.says(LAYERS)
            assertEquals(false, its.app.share.knows.value)
            page.says(KNOWS)
            assertEquals("too late", false, its.app.share.knows.value)
            its.becomes(its.app.share::asks)
            assertEquals(emptyList<String>(), page.shares())
            page.calls.close()
            runCurrent()
            assertNull(its.app.share.knows.value)
        }

    @Test
    fun `nothing is told before the user sees the page with the app open`() =
        sharing { its ->
            its.app.isSeen.value = false
            its.comes()
            val page = its.opens()
            assertEquals(emptyList<String>(), page.shares())
            inUse.value = false
            its.becomes { its.app.isSeen.value = true }
            assertEquals("locked", emptyList<String>(), page.shares())
            its.becomes { inUse.value = true }
            assertEquals(listOf("share 1"), page.shares())
            its.becomes { inUse.value = false }
            its.becomes { inUse.value = true }
            assertEquals("it still asks", listOf("share 1"), page.shares())
        }

    @Test
    fun `what is in it does not go to a page behind the lock`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            its.becomes { inUse.value = false }
            page.of("take")
            assertEquals(listOf("share 1"), page.shares())
            its.becomes { inUse.value = true }
            assertEquals(listOf("share 1", "share-content 1"), page.shares())
        }

    private fun ScriptedPage.image(word: String) = calls.images.image(word)

    /** What takes the page from before the user, with what brings it back. */
    private fun waysOff(its: Sharing): Map<String, (Boolean) -> Unit> =
        mapOf(
            "the app is locked" to { inUse.value = it },
            "the app's own screen is there" to { its.app.isSeen.value = it },
        )

    @Test
    fun `as the lock closes among several images the page gets no more of them, nor later on`() =
        sharing { its ->
            its.comes(images = 5)
            val page = its.opens()
            for ((how, sees) in waysOff(its)) {
                page.of("take")
                val (first, second, third) = page.words()
                assertTrue(how, page.image(first) is Drawn.Anew)
                val before = drawn
                asItIsDrawn = { sees(false) }
                assertNull("$how while it is drawn", page.image(third))
                asItIsDrawn = {}
                runCurrent()
                assertNull(how, page.image(second))
                its.becomes { sees(true) }
                for (word in page.words()) assertNull("$how, and is back", page.image(word))
                assertEquals("no other was looked into", before + 1, drawn)
                assertEquals("the page still has it", 1L, its.shares.placing.now.value)
                assertNotNull(its.waits)
            }
            page.of("take")
            assertTrue("chosen anew", page.image(page.words().first()) is Drawn.Anew)
        }

    @Test
    fun `whoever locks the phone while it is read keeps what is in it from the page`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            for ((how, sees) in waysOff(its)) {
                val before = page.told("share-content").size
                safe.beforeOpening = { sees(false) }
                page.of("take")
                safe.beforeOpening = {}
                assertEquals(how, before, page.told("share-content").size)
                its.becomes { sees(true) }
                assertEquals("$how, and is back", before + 1, page.told("share-content").size)
            }
            safe.beforeOpening = { its.app.isAway.value = true }
            page.of("take")
            assertEquals("share-gone 1", page.shares().last())
            safe.beforeOpening = {}
            its.becomes { its.app.isAway.value = false }
            assertEquals("share 1", page.shares().last())
            assertNull(its.shares.placing.now.value)
        }

    @Test
    fun `a page that the user does not see has nothing dropped`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            its.becomes { inUse.value = false }
            page.of("take")
            page.of("dropped")
            assertNotNull(its.waits)
            assertNull(its.shares.placing.now.value)
            its.becomes { inUse.value = true }
            assertEquals("as if they had turned away", listOf("share 1"), page.shares())
            its.becomes(its.app.share::asks)
            page.of("dropped")
            assertNull(its.waits)
        }

    @Test
    fun `once the user turned away it is told again only as they ask for it`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            page.of("later")
            its.becomes { its.app.isSeen.value = false }
            its.becomes { its.app.isSeen.value = true }
            assertEquals(listOf("share 1"), page.shares())
            assertNotNull(its.waits)
            its.becomes(its.app.share::asks)
            assertEquals(listOf("share 1", "share 1"), page.shares())
            page.of("take")
            page.of("later")
            assertNull(its.shares.placing.now.value)
            assertNotNull(its.waits)
            assertEquals(emptyList<Any>(), page.log.filter { it["type"] == "share-gone" })
            for (word in page.words()) assertNull(page.calls.images.image(word))
        }

    @Test
    fun `one that the user drops there is deleted, and no decoder ever got its images`() =
        sharing { its ->
            its.comes(images = 2)
            val page = its.opens()
            page.of("dropped")
            assertNull(its.waits)
            assertEquals(emptyList<String>(), its.files())
            assertEquals(0, drawn)
            assertEquals(listOf("share 1"), page.shares())
        }

    @Test
    fun `one that is dropped in the app is gone for the page, with its images`() =
        sharing { its ->
            its.comes(images = 1)
            val page = its.opens()
            page.of("take")
            val word = page.words().single()
            its.becomes { its.shares.drops(1) }
            assertEquals(listOf("share 1", "share-content 1", "share-gone 1"), page.shares())
            assertNull(page.calls.images.image(word))
            assertNull(its.shares.placing.now.value)
            assertEquals(0, drawn)
            page.of("take")
            assertEquals("share-gone 1", page.shares().last())
            page.of("placed")
            page.of("dropped")
            assertEquals(4, page.shares().size)
        }

    @Test
    fun `as another host is shown the page has none, and is asked again once it is back`() =
        sharing { its ->
            its.comes(images = 1)
            val page = its.opens()
            page.of("take")
            val word = page.words().single()
            its.becomes { its.app.isAway.value = true }
            assertEquals("share-gone 1", page.shares().last())
            assertNull(page.calls.images.image(word))
            for (says in listOf("dropped", "placed", "later")) page.of(says)
            assertNotNull("what it says counts for nothing", its.waits)
            its.becomes { its.app.isAway.value = false }
            assertEquals("share 1", page.shares().last())
            assertEquals(true, page.told("share").last()["again"])
        }

    @Test
    fun `a page cannot take, place or drop one that it was not told of`() =
        sharing { its ->
            val page = its.opens()
            page.of("take", share = 7)
            assertEquals(listOf("share-gone 7"), page.shares())
            its.comes()
            for (says in listOf("placed", "dropped", "later")) page.of(says, share = 2)
            assertNotNull(its.waits)
            page.of("placed")
            assertNotNull("it was never given what is in it", its.waits)
        }

    @Test
    fun `the second waits until the first is placed, and is told then`() =
        sharing { its ->
            its.comes("the first")
            val page = its.opens()
            page.of("take")
            its.comes("the second")
            assertEquals(listOf("share 1", "share-content 1"), page.shares())
            page.of("placed")
            assertEquals("share 2", page.shares().last())
            page.of("take", share = 2)
            assertEquals("the second", page.told("share-content").last()["text"])
        }

    /** The page does not say it before it has said its text, and the app deletes nothing before that. */
    @Test
    fun `it is deleted once the phone's disk has the text, also if the page is gone by then`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            page.says(ScriptedPage.DRAFTS)
            page.of("take")
            page.calls.hears(ScriptedPage.draft("1/message/12", "Water the roses"))
            page.calls.hears("""{"type":"share-placed","share":1}""")
            page.calls.close()
            assertEquals(listOf("1"), its.files())
            runCurrent()
            assertEquals(emptyList<String>(), its.files())
            val next = its.app.loads()
            next.says("""{"type":"hello","speaks":[1]}""")
            assertTrue("roses" in "${next.told("hello").single()}")
        }

    @Test
    fun `where the page goes in the middle the next one is told that it may be somewhere`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            page.of("take")
            page.calls.close()
            runCurrent()
            assertNull(its.shares.placing.now.value)
            val next = its.opens()
            assertEquals(true, next.told("share").single()["again"])
        }

    @Test
    fun `one that cannot be read any more is gone for the page, and lost for the user`() =
        sharing { its ->
            its.comes()
            val page = its.opens()
            safe.replacesKey()
            page.of("take")
            assertEquals(listOf("share 1", "share-gone 1"), page.shares())
            assertTrue(its.shares.isLost.value)
            assertNull(its.shares.placing.now.value)
        }

    @Test
    fun `whatever a page says of shares again and again breaks nothing`() =
        sharing { its ->
            its.comes(images = 1)
            val page = its.opens()
            repeat(50) {
                for (says in listOf("take", "take", "later", "placed")) {
                    page.calls.hears("""{"type":"share-$says","share":1}""")
                }
                page.calls.hears(KNOWS)
            }
            runCurrent()
            assertNotNull(its.waits)
            assertNull(its.shares.placing.now.value)
        }

    private companion object {
        const val KNOWS = """{"type":"shares"}"""
        const val LAYERS = """{"type":"layers","open":0}"""
    }
}
