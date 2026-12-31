package dev.kauneckas.swarmed.share

import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.page.FINGERPRINT_FILE
import dev.kauneckas.swarmed.page.TestPage
import dev.kauneckas.swarmed.rust.Answer
import dev.kauneckas.swarmed.rust.AskFailed
import dev.kauneckas.swarmed.rust.Asked
import dev.kauneckas.swarmed.rust.CameOf
import dev.kauneckas.swarmed.rust.Heard
import dev.kauneckas.swarmed.rust.Host
import dev.kauneckas.swarmed.rust.Kept
import dev.kauneckas.swarmed.rust.Phone
import dev.kauneckas.swarmed.rust.PhoneKey
import dev.kauneckas.swarmed.rust.Press
import dev.kauneckas.swarmed.rust.PushDone
import dev.kauneckas.swarmed.rust.PushFailed
import dev.kauneckas.swarmed.rust.PushRegistration
import dev.kauneckas.swarmed.rust.PushStood
import dev.kauneckas.swarmed.rust.PushTried
import dev.kauneckas.swarmed.rust.RegisteringAtRest
import dev.kauneckas.swarmed.rust.RelaysTold
import dev.kauneckas.swarmed.rust.Request
import dev.kauneckas.swarmed.rust.Rust
import dev.kauneckas.swarmed.rust.Standing
import dev.kauneckas.swarmed.rust.Way
import dev.kauneckas.swarmed.rust.Welcome
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.emptyFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.flow
import kotlinx.coroutines.flow.map
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.Collections
import kotlin.time.Duration.Companion.seconds

/**
 * A host with Swarmed's own UI, whose files are in [folder] as `pnpm build` writes them. **It does nothing:**
 * each command is answered with what `assets/host/answers.json` has for it, and written down with what
 * came along.
 */
internal class HostToTry(
    private val folder: File,
) {
    /** Every command that was asked for, in order, with its arguments. */
    val commands: MutableList<String> = Collections.synchronizedList(mutableListOf())

    private val answers =
        InstrumentationRegistry.getInstrumentation().context.assets.open("host/answers.json").use {
            JSONObject(it.reader().readText())
        }

    private val fingerprint = File(folder, FINGERPRINT_FILE).readText().trim()

    val welcome = Welcome(VERSION, listOf(1u), fingerprint)

    fun answers(what: Request.What): Asked =
        Asked.Answered(
            when (what) {
                is Request.What.File -> file(what.path.removePrefix("/").ifEmpty { "index.html" })
                is Request.What.View -> Answer(404, emptyMap(), ByteArray(0))
                is Request.What.Listing -> json(listing())
                is Request.What.Call -> called(what)
            },
        )

    private fun file(name: String): Answer {
        val file = File(folder, name)
        if (!file.isFile) return Answer(404, emptyMap(), ByteArray(0))
        return Answer(200, TestPage.policy + mapOf(TYPE to typeOf(file)), file.readBytes())
    }

    private fun typeOf(file: File): String =
        when (file.extension) {
            "css" -> "text/css"
            "svg" -> "image/svg+xml"
            "woff2" -> "font/woff2"
            else -> TestPage.typeOf(file.name)
        }

    private fun listing(): String {
        val commands = JSONArray()
        answers.keys().forEach { commands.put(JSONObject().put("name", it).put("ordered", false)) }
        return JSONObject()
            .put("version", VERSION)
            .put("commands", commands)
            .put("max_body_bytes", MOST)
            .put("ui", fingerprint)
            .put("run", "0".repeat(32))
            .toString()
    }

    private fun called(what: Request.What.Call): Answer {
        commands += "${what.command} ${String(what.arguments)}"
        return json(answers.get(what.command).toString())
    }

    private fun json(said: String) =
        Answer(200, mapOf(TYPE to "application/json"), said.toByteArray())

    private companion object {
        const val VERSION = "0.4.41"
        const val TYPE = "Content-Type"
        const val MOST = 32 * 1024 * 1024
    }
}

/** The app's own Rust side, but that every link leads to this [host], which is no further than here. */
internal class RustToTry(
    private val real: Rust,
    private val host: HostToTry,
) : Rust by real {
    override fun phone(
        key: PhoneKey,
        appVersion: String,
    ): Phone = To(real.phone(key, appVersion), host)

    private class To(
        phone: Phone,
        private val its: HostToTry,
    ) : Phone by phone {
        override fun keep(
            host: Host,
            atRest: Boolean,
        ): Kept = LinkToTry(its, atRest)
    }
}

/** A link to [host], which is up whenever the app wants one. */
private class LinkToTry(
    private val host: HostToTry,
    atRest: Boolean,
) : Kept {
    private val isUp = MutableStateFlow(!atRest)

    override val standing: Flow<Standing> =
        isUp.map { if (it) Standing.Up(host.welcome, Way.Direct) else Standing.Reaching(null) }

    override val relays: Flow<RelaysTold> = emptyFlow()

    override val events: Flow<Heard> =
        flow {
            isUp.first { it }
            while (isUp.value) {
                emit(Heard.Line("""{"ping":${System.currentTimeMillis()}}"""))
                delay(5.seconds)
            }
        }

    override suspend fun ask(request: Request): Asked {
        if (request.what !is Request.What.Call) isUp.first { it }
        return if (isUp.value) host.answers(request.what) else AskFailed.NotSent
    }

    override suspend fun cameOf(press: Press): CameOf = CameOf.NotDone

    override fun tryNow() {
        isUp.value = true
    }

    override fun rest() {
        isUp.value = false
    }

    override fun end() = rest()

    override suspend fun pushStanding(): PushStood = PushStood.Stands(false, null, false)

    override suspend fun pushRegister(to: PushRegistration): PushDone = PushFailed.TooOld

    override suspend fun pushEnd(): PushDone = PushFailed.TooOld

    override suspend fun pushTry(): PushTried = PushFailed.TooOld

    override fun pushRegisterAtRest(to: PushRegistration): RegisteringAtRest =
        object : RegisteringAtRest {
            override suspend fun answered(): PushDone = PushFailed.TooOld

            override fun end() = Unit
        }
}
