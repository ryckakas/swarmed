package dev.kauneckas.swarmed

import dev.kauneckas.swarmed.hosts.KeptHosts
import dev.kauneckas.swarmed.hosts.MadeUpCode
import dev.kauneckas.swarmed.hosts.MadeUpLink
import dev.kauneckas.swarmed.hosts.MadeUpRust
import dev.kauneckas.swarmed.hosts.Phones
import dev.kauneckas.swarmed.hosts.Ready
import dev.kauneckas.swarmed.hosts.Saved
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.hosts.StartsHosts
import dev.kauneckas.swarmed.page.HostPage
import dev.kauneckas.swarmed.page.HostPages
import dev.kauneckas.swarmed.page.MadeUpUi
import dev.kauneckas.swarmed.page.PageFiles
import dev.kauneckas.swarmed.page.PageOnScreen
import dev.kauneckas.swarmed.page.ScriptedPage
import dev.kauneckas.swarmed.page.ScriptedView
import dev.kauneckas.swarmed.page.ScriptedWeb
import dev.kauneckas.swarmed.page.said
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Delay
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.InternalCoroutinesApi
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.TestDispatcher
import kotlinx.coroutines.test.TestScope
import kotlinx.coroutines.test.runCurrent
import org.junit.Assert.assertTrue
import org.robolectric.RuntimeEnvironment
import java.io.File
import kotlin.coroutines.CoroutineContext

/**
 * What the tests share that kill the app at any moment and start it again from what is on the phone
 * then: the hosts and the pages of the app itself, over a Rust side and a WebView that are made up.
 */
@OptIn(ExperimentalCoroutinesApi::class)
open class StartsApp : StartsHosts() {
    internal val ui = MadeUpUi("one")

    /** All that is on the phone: the files of the app, and the profiles that WebView has. */
    internal class Phone(
        val root: File,
        val profiles: MutableMap<String, String>,
    )

    /** The app over [phone], from one start until it is killed. */
    internal inner class Running(
        private val test: TestScope,
        val phone: Phone,
        /** Another each time, as the app has: what goes from one to the next can be killed between. */
        private val beside: () -> CoroutineDispatcher,
        /** Whether the user has it before them as it starts, or Android only started it for a push. */
        isOpen: Boolean,
    ) {
        val root get() = phone.root
        val watched = MadeUpWatch(test.backgroundScope).apply { inUse.value = isOpen }
        val rust = MadeUpRust()
        val web = ScriptedWeb(phone.profiles)
        val hosts =
            KeptHosts(
                File(root, "hosts"),
                Phones(rust, safe, "1"),
                { now },
                scope(),
                wanted,
                forNotices,
            )
        val pages =
            HostPages(
                hosts,
                PageFiles(File(root, "pages"), beside(), safe) { now },
                web,
                madeUpBridge(StandardTestDispatcher(test.testScheduler)),
                watched.watch,
                scope(),
            )

        private val runs = mutableMapOf<HostPage, Job>()

        init {
            test.backgroundScope.launch { pages.alive.collect(::showsAll) }
            test.runCurrent()
        }

        /** As the screens do it: each page that there is, in a WebView of its own. */
        private fun showsAll(alive: HostPages.Alive) {
            (runs.keys - alive.all.toSet()).forEach { runs.remove(it)?.cancel() }
            for (page in alive.all) {
                runs.getOrPut(page) { test.backgroundScope.launch { page.runs() } }
            }
        }

        private suspend fun HostPage.runs() =
            sight.map { it.isLoaded }.distinctUntilChanged().collectLatest {
                val screen = RuntimeEnvironment.getApplication()
                if (it) PageOnScreen(this, web, flowOf(true)).run(screen)
            }

        private fun scope() = CoroutineScope(test.backgroundScope.coroutineContext + beside())

        val link: MadeUpLink get() = rust.links.single()

        /** The WebView of the host that is shown. */
        val view: ScriptedView get() = web.opened.last { it.profile == onHost.host.profile }
        val onHost get() = hosts.shown.value as Shown.OnHost

        fun says(standing: Standing) {
            link.says(standing)
            test.runCurrent()
        }

        /** The host is there and hands out its UI. */
        fun comes() {
            link.answers = { request ->
                when (val what = request.what) {
                    is Request.What.File -> Asked.Answered(ui.answers(what.path))
                    else -> said("null")
                }
            }
            says(ui.up)
            test.runCurrent()
        }

        suspend fun pairs(
            code: MadeUpCode = studio,
            name: String = "Studio",
        ) {
            val attempt = (hosts.ready(code) as Ready.Go).attempt
            attempt.numberCame(name)
            assertTrue(attempt.paired() is Saved.Yes)
            test.runCurrent()
        }

        /** The page is on the screen, has kept something, and has the app keep what is the user's. */
        fun draws() {
            view.draws()
            view.says(look("dark"))
            view.says(ScriptedPage.DRAFTS)
            view.says(ScriptedPage.draft("1/message/12", "Please water the roses"))
            web.profiles[view.profile] = "a draft"
            test.runCurrent()
        }

        /** The look that the next page would have. */
        fun look(): String? =
            pages.alive.value.shown
                ?.ui
                ?.look
                ?.now
                ?.value
                ?.text
    }

    /** What the next page would be given of what was typed. */
    internal fun Running.typed(): List<String> =
        checkNotNull(pages.alive.value.shown)
            .ui.drafts
            .meets()
            .given
            .map { it.text }

    internal fun look(text: String) = """{"type":"look","text":"$text","background":"#1a1420"}"""

    internal fun Phone.look() = File(root, "pages/${id()}/look")

    internal fun TestScope.start(
        phone: Phone = Phone(File(temporary.root, "phone"), mutableMapOf()),
        isOpen: Boolean = true,
        beside: () -> CoroutineDispatcher = { StandardTestDispatcher(testScheduler) },
    ) = Running(this, phone, beside, isOpen)

    /** The app with a host that is paired, and with all that there ever is of one on the phone. */
    internal suspend fun TestScope.paired(root: String = "phone"): Running {
        val app = start(Phone(File(temporary.root, root), mutableMapOf()))
        app.pairs()
        app.comes()
        app.draws()
        return app
    }

    internal fun Phone.copy(name: String): Phone {
        val copy = File(temporary.root, name)
        root.copyRecursively(copy)
        return Phone(copy, profiles.toMutableMap())
    }

    /** What is in each file, whatever its name, and what is in WebView's profiles. */
    internal fun Phone.all(): Map<String, String> =
        root
            .walk()
            .filter(File::isFile)
            .associate { it.relativeTo(root).path to String(it.readBytes(), Charsets.ISO_8859_1) }
            .plus(profiles.mapKeys { (name, _) -> "profile $name" })

    /** What the files of a host are named by. */
    internal fun id(code: MadeUpCode = studio) = PageFiles.nameOf(code.id())

    /** Runs what is given to [inner], and calls [ran] after each. */
    @OptIn(InternalCoroutinesApi::class)
    internal class After(
        private val inner: TestDispatcher,
        private val ran: () -> Unit,
    ) : CoroutineDispatcher(),
        // Else what waits for a while would do so by the computer's clock.
        Delay by inner {
        override fun dispatch(
            context: CoroutineContext,
            block: Runnable,
        ) = inner.dispatch(context) {
            block.run()
            ran()
        }
    }

    /** How the phone is after each step of [does] that changed it, and before the first. */
    internal suspend fun TestScope.moments(
        phone: Phone,
        name: String,
        isOpen: Boolean = true,
        does: suspend (Running) -> Unit,
    ): List<Phone> {
        val moments = mutableListOf(phone.copy("$name-0"))
        val looks = {
            if (phone.all() != moments.last().all()) moments += phone.copy("$name-${moments.size}")
        }
        does(start(phone, isOpen) { After(StandardTestDispatcher(testScheduler), looks) })
        looks()
        return moments
    }

    /** What an app leaves that is killed while it deletes the UI: one file after the other goes. */
    internal fun Phone.halfDeleted(name: String): List<Phone> {
        val files = File(root, "pages").walkBottomUp().toList()
        return files.indices.map { count ->
            copy("$name-half-$count").also { half ->
                val gone = files.take(count).map { it.toRelativeString(root) }
                gone.forEach { File(half.root, it).delete() }
            }
        }
    }
}
