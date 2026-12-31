package dev.kauneckas.swarmed.notices

import androidx.test.platform.app.InstrumentationRegistry
import dev.kauneckas.swarmed.SwarmedApp
import org.junit.runner.notification.RunListener
import java.util.Collections

/**
 * Has no test on a device reach Google, whatever it does with the app: another push library is in the
 * place of the real one.
 *
 * - **No test has to ask for it,** and none can forget it: the manifest beside this names it to the
 *   runner.
 * - **It is there before the app starts.** The runner makes it before Android tells the app that it has
 *   started. Later the app could have asked for an address already, for a host that the test build is
 *   paired with.
 */
class AsksNobody : RunListener() {
    init {
        val test = InstrumentationRegistry.getInstrumentation()
        (test.targetContext.applicationContext as SwarmedApp).pushes = PushesToNobody()
    }
}

/** A push library that asks nobody and never answers. It notes in [log] what it is told. */
class PushesToNobody : PushLibrary {
    val log: MutableList<String> = Collections.synchronizedList(mutableListOf())

    override fun register(instance: Instance): Boolean = log.add("register ${instance.name}")

    override fun unregister(name: String) {
        log += "unregister $name"
    }

    override fun isOver(token: String) {
        log += "$token is over"
    }

    override fun keepsOnly(signers: Set<String>) {
        log += "keeps only $signers"
    }
}
