package dev.kauneckas.swarmed.notices

import android.content.Context
import org.unifiedpush.android.connector.data.PublicKeySet
import org.unifiedpush.android.connector.keys.DefaultKeyManager

/**
 * Has the push library itself know registrations for which nobody asked Google.
 *
 * `UnifiedPush.register` writes one down and then asks. So this writes it down alone, into the library's
 * own store. That is not meant for others, so with a newer library this may have to change.
 */
class LibraryKnows(
    private val context: Context,
) {
    private val keys = DefaultKeyManager(context)
    private val store: Any =
        with(Class.forName("org.unifiedpush.android.connector.internal.DBStore")) {
            checkNotNull(getField("Companion").get(null).calls("get", context))
        }
    private val known = mutableListOf<Instance>()

    /** Gives what a push for this [instance] is sent to. */
    fun knows(instance: Instance): String {
        known += instance
        store.calls("getDistributor").calls("setPrimary", context.packageName)
        val none = emptySet<Any>()
        val all = registrations().calls("set", instance.name, null, instance.signer, keys, none)
        return (all as Set<*>).single().calls("getToken") as String
    }

    /** What a host encrypts by. */
    fun keysOf(instance: Instance): PublicKeySet = checkNotNull(keys.getPublicKeySet(instance.name))

    fun opens(
        instance: Instance,
        push: ByteArray,
    ): ByteArray? = keys.decrypt(instance.name, push)

    /** Takes away what is in there of a test. */
    fun forgets() = known.forEach { registrations().calls("remove", it.name, keys) }

    private fun registrations() = store.calls("getRegistrations")

    private fun Any?.calls(
        name: String,
        vararg with: Any?,
    ): Any? {
        val all = checkNotNull(this).javaClass.methods
        return all.single { it.name == name && it.parameterCount == with.size }.invoke(this, *with)
    }
}
