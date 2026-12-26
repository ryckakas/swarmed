package dev.kauneckas.swarmed

import android.app.Application
import android.content.Context
import android.util.Log
import dev.kauneckas.swarmed.rust.Loaded
import dev.kauneckas.swarmed.rust.loadRust
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * The app itself, which Android makes once for each of its processes, before any screen.
 *
 * So it owns what there may be only one of: the Rust side now, and the phones that hosts know it as
 * once it can pair. For that to stay one, no part of the app ever names a process of its own in the
 * manifest.
 */
open class SwarmedApp(
    private val load: (Context) -> Loaded = ::loadRust,
    /** Where it loads: it reads the library from the disk, and the first screen does not wait. */
    private val besideTheScreen: CoroutineDispatcher = Dispatchers.IO,
) : Application() {
    private val loaded = MutableStateFlow<Loaded?>(null)

    /** The Rust side, or null as long as it loads. */
    val rust: StateFlow<Loaded?> = loaded.asStateFlow()

    override fun onCreate() {
        super.onCreate()
        CoroutineScope(besideTheScreen).launch {
            val came = load(this@SwarmedApp)
            if (came is Loaded.Failed) {
                Log.e("Swarmed", "The Rust side of the app did not load", came.why)
            }
            loaded.value = came
        }
    }
}
