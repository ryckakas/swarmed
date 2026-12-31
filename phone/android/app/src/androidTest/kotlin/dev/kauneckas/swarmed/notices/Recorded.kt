package dev.kauneckas.swarmed.notices

import androidx.test.platform.app.InstrumentationRegistry

/** What a host sends, as it was recorded: `host-push-….json` in crates/protocol/recorded. */
fun recorded(push: String): ByteArray =
    InstrumentationRegistry
        .getInstrumentation()
        .context.assets
        .open("host-push-$push.json")
        .use { it.readBytes() }
