package dev.kauneckas.swarmed.notices

import java.util.Collections

/** A push library that asks nobody, and answers what a test says. It notes in [log] what it is told. */
class ScriptedPushes : PushLibrary {
    val log: MutableList<String> = Collections.synchronizedList(mutableListOf())

    /** Whether it can ask for an address. */
    var isWell = true

    /** What the app hears of it, before it has said that it asks. */
    var answers: (Instance) -> Unit = {}

    override fun register(instance: Instance): Boolean {
        log += "register ${instance.name} for ${instance.signer}"
        if (isWell) answers(instance)
        return isWell
    }

    override fun unregister(name: String) {
        log += "unregister $name"
    }

    /** What a test looks at as Google has heard of an end, on the thread that the pushes come on. */
    var whenOver: () -> Unit = {}

    override fun isOver(token: String) {
        whenOver()
        log += "$token is over"
    }

    override fun keepsOnly(signers: Set<String>) {
        log += "keeps only $signers"
    }
}
