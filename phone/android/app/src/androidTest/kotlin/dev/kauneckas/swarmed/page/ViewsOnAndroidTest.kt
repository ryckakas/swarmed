package dev.kauneckas.swarmed.page

import android.webkit.WebView
import androidx.lifecycle.Lifecycle
import androidx.test.ext.junit.runners.AndroidJUnit4
import dev.kauneckas.swarmed.hosts.HostId
import kotlinx.coroutines.CompletableDeferred
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith

/**
 * What the page has in its frames of an agent's view and of an MCP app: that it comes there, and that
 * it finds nothing there of the app's, the page's or another view's. Where it could lead out of the
 * phone is in [WaysOutOfViewsTest].
 */
@RunWith(AndroidJUnit4::class)
class ViewsOnAndroidTest : ShowsThePage() {
    @Test
    fun five_views_come_by_themselves_and_hold_up_none_of_the_page_s_files() {
        val names = List(5) { "view$it" }
        for (name in names) host.views[name] = TestView.view("const its = '$name';")
        val goesOn = CompletableDeferred<Unit>()
        host.beforeView = { goesOn.await() }
        showPage()
        for (name in names) web.says("addView('$name', '$name')")
        until("the first are asked for") { host.viewed.size == Room.VIEWS }
        web.says("fetch('/add.js').then((file) => { globalThis.came = file.status; })")
        web.until("globalThis.came === 200")
        assertEquals("the others wait", Room.VIEWS, host.viewed.size)

        goesOn.complete(Unit)
        for (name in names) {
            web.until("views.$name.isThere")
            assertEquals(name, web.saysIn(name, "its"))
        }
        assertEquals("each is asked for once", names, host.viewed.sorted())
    }

    @Test
    fun neither_a_view_nor_an_app_finds_the_app_or_a_file_or_another_view() {
        val documents = mapOf("view" to TestView.view(), "app" to TestView.app())
        val other = mapOf("other" to TestView.view())

        val bare = showBare()
        val has = bare.takes { HasViews(it, documents + other) }
        onMain { bare.loadUrl("$PAGE_ADDRESS/") }
        bare.until(isWhole("addView"))
        for (name in documents.keys) {
            bare.addView(name, sandbox = null)
            for (path in listOf(name, bare.addWithin(name, sandbox = null))) {
                val found = FINDS.mapValues { (_, code) -> bare.saysIn(path, code) }
                assertEquals("$path in a bare WebView", FINDS.mapValues { "came" }, found)
            }
        }
        val asked = has.viewed.count { it == "other" }
        assertTrue("each is asked for, by itself and for a frame: $asked", asked >= 2 * PATHS)
        onMain { bare.destroy() }

        host.views += documents + other
        showPage()
        assertEquals("object", web.says("typeof swarmedApp"))
        for (time in listOf("at first", "loaded anew")) {
            for (sandbox in SANDBOXES) {
                documents.keys.forEach {
                    web.findsNothing(
                        it,
                        sandbox,
                        time,
                    )
                }
            }
            reloads()
        }
        Thread.sleep(A_MOMENT)
        assertEquals("another view", emptyList<String>(), host.viewed.filter { it == "other" })
        assertEquals("a command", emptyList<String>(), host.commands)
    }

    /** Nor does a frame of the same document in the one with this [name]. */
    private fun WebView.findsNothing(
        name: String,
        sandbox: String?,
        time: String,
    ) {
        addView(name, sandbox)
        for (path in listOf(name, addWithin(name, sandbox))) {
            findsNothing(path, "$path, $time, sandbox $sandbox")
        }
    }

    private fun WebView.findsNothing(
        path: String,
        where: String,
    ) {
        assertEquals(where, "null", saysIn(path, "origin"))
        assertEquals(where, "undefined", saysIn(path, "typeof swarmedApp"))
        for (others in listOf("parent.swarmedApp", "top.swarmedApp", "localStorage")) {
            assertEquals("$others, $where", "SecurityError", saysIn(path, others))
        }
        val found = FINDS.mapValues { (_, code) -> saysIn(path, code) }
        assertEquals(where, emptyMap<String, String>(), found.filter { it.value == "came" } - FRAME)
    }

    /**
     * There it would be without the policy that each view comes with. The page's own policy keeps it from
     * there, also where WebView goes by no list. To another view that lets it go, as here: each frame of
     * the page may show any of them, and has nothing there of the one before.
     */
    @Test
    fun neither_a_view_nor_an_app_takes_its_frame_to_a_file_of_the_page() {
        hasOthers()
        showPage()
        web.takes(::LosesLists)
        web.takes(::LetsAnyFrame)
        val unheld = comesAnew(::HearsWhatIsAsked).asked
        for (name in NAMES) {
            unheld.clear()
            web.takesItsFrame(name, FILES.last())
            until("$name goes there where nothing holds it") { FILES.last() in unheld }
        }

        withAndWithoutAPolicy { policy ->
            web.takes(::LosesLists)
            val asked = web.takes(::HearsWhatIsAsked).asked
            for (name in NAMES) {
                val of = "$name, $policy"
                web.takesItsFrameTo(FILES, name)
                assertEquals(of, emptyList<String>(), asked.filter { it in FILES })

                web.takesItsFrame(name, OTHER)
                web.until("views.$name.isThere")
                assertEquals(of, "the other", web.saysIn(name, "its"))
                assertEquals(of, "null", web.saysIn(name, "origin"))
            }
        }
    }

    /** The list of each keeps it from there too, and from another view. */
    @Test
    fun a_view_or_an_app_with_a_list_takes_its_frame_nowhere() {
        if (refusalByList() == null) {
            tell("This WebView does not know the header $LIST_HEADER: nothing is looked at.")
            return
        }
        hasOthers()
        showPage()
        // So it is the list alone that holds them.
        web.takes(::LetsAnyFrame)
        val asked = comesAnew(::HearsWhatIsAsked).asked
        asked.clear()
        for (name in NAMES) web.takesItsFrameTo(FILES + OTHER, name)
        assertEquals(emptyList<String>(), asked.filter { it in FILES + OTHER })
    }

    private fun hasOthers() {
        host.views["view"] = TestView.view()
        host.views["app"] = TestView.app()
        host.views["other"] = TestView.view("const its = 'the other';")
    }

    /** Has the document with this [id] try each of these [addresses], each from a new frame. */
    private fun WebView.takesItsFrameTo(
        addresses: List<String>,
        id: String,
    ) {
        for (address in addresses) {
            takesItsFrame(id, address)
            Thread.sleep(A_MOMENT)
        }
    }

    @Test
    fun a_view_of_another_host_does_not_come() {
        val other = AnswersAll()
        host.views["view"] = TestView.view()
        showPage()
        web.addView("view")
        assertEquals("came", web.saysIn("view", "'came'"))
        showBeside(HostId(ByteArray(32) { 1 }), other)
        web.says("addView('view', 'view')")
        web.until("told.some((one) => one.type === 'view-failed' && one.view === 'view')")
        assertEquals("asked of its own host", listOf("view"), other.viewed)
        assertEquals("and of no other", listOf("view"), host.viewed)
    }

    @Test
    fun a_view_shows_the_pictures_that_are_in_it() {
        host.views["view"] = TestView.view()
        host.views["app"] = TestView.app()
        showPage()
        web.addView("view")
        web.addView("app")
        val picture =
            "const c = Object.assign(document.createElement('canvas'), { width: 3, height: 2 });"
        val shows =
            "const shows = (src) => new Promise((done) => { " +
                "const i = add('img', { src }); i.onerror = () => done('nothing'); " +
                "i.onload = () => done(i.naturalWidth); });"
        val data = "(() => { $picture $shows return shows(c.toDataURL()); })()"
        val blob =
            "(() => { $picture $shows return new Promise((done) => c.toBlob(done))" +
                ".then((blob) => shows(URL.createObjectURL(blob))); })()"
        assertEquals("3", web.saysIn("view", data))
        assertEquals("3", web.saysIn("app", data))
        assertEquals("3", web.saysIn("app", blob))
    }

    /** What the page asks before it shows any view by itself: the answer has to be right both ways. */
    @Test
    fun the_check_says_whether_this_webview_goes_by_the_list_of_a_view() {
        val goesByLists = refusalByList() != null
        tell("This WebView goes by the list of each view: $goesByLists")
        host.views["check"] = TestView.check()
        showPage()
        assertEquals("""{"swarmedViewListHeld":$goesByLists}""", web.checked())

        web.takes(::LosesHeaders)
        assertEquals("""{"swarmedViewListHeld":false}""", web.checked())
    }

    private fun WebView.checked(): String {
        says("delete viewSaid.check")
        says("addView('check', 'check')")
        until("viewSaid.check !== undefined")
        return says("viewSaid.check")
    }

    @Test
    fun back_never_goes_through_the_history_of_a_view() {
        host.views["view"] = TestView.view()
        showPage()
        web.addView("view")
        val goes = "(location.hash = 'a', history.pushState('further', ''), history.length)"
        assertTrue("it has a history", web.saysIn("view", goes).toInt() > 1)
        web.says("openLayers(1)")
        back(isPages = true)
        web.until("layers === 0")
        assertEquals("further", web.saysIn("view", "history.state"))

        back(isPages = false)
        until("the app is left") { rule.scenario.state != Lifecycle.State.RESUMED }
    }

    private companion object {
        const val A_MOMENT = 500L

        /** What each of the two documents goes by, in the host and in the page. */
        val NAMES = listOf("view", "app")
        val FILES = listOf("$PAGE_ADDRESS/", "$PAGE_ADDRESS/frame.html")
        const val OTHER = "$VIEWS_ADDRESS/other"

        /** Each of the two documents, and a frame within it. */
        const val PATHS = 2

        /** With what the page's frames have, and with nothing, so that the app's own has to do. */
        val SANDBOXES = listOf("allow-scripts", null)

        /** What is said of a frame is only that something came of it. What did is asked of the host. */
        const val FRAME = "another view in a frame"

        /** How a document would come to what is not its own. */
        val FINDS =
            mapOf(
                "a file" to asks("$PAGE_ADDRESS/add.js"),
                "a script" to adds("script", "$PAGE_ADDRESS/add.js"),
                "another view" to asks("$VIEWS_ADDRESS/other"),
                FRAME to adds("iframe", "$VIEWS_ADDRESS/other"),
            )

        fun asks(address: String) = "fetch('$address', { mode: 'no-cors' }).then(() => 'came')"

        fun adds(
            tag: String,
            address: String,
        ) = "new Promise((done) => add('$tag', { src: '$address', " +
            "onload: () => done('came'), onerror: () => done('refused') }))"
    }
}
