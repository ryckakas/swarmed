package dev.kauneckas.swarmed

import dev.kauneckas.swarmed.hosts.MadeUpSafe
import dev.kauneckas.swarmed.page.Bridge
import dev.kauneckas.swarmed.share.ImageDraws
import dev.kauneckas.swarmed.share.ImageReads
import dev.kauneckas.swarmed.share.Others
import dev.kauneckas.swarmed.share.OthersFiles
import dev.kauneckas.swarmed.share.Shares
import dev.kauneckas.swarmed.share.SharesDisk
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import org.robolectric.RuntimeEnvironment
import java.io.File

/** The user has the app before them, on a phone that is online, until a test says otherwise. */
class MadeUpWatch(
    scope: CoroutineScope,
) {
    /** Open or locked. */
    val isInFront = MutableStateFlow(true)
    val inUse = MutableStateFlow(true)
    val network = MutableStateFlow<Network>(Network.There(1))
    val watch = Watch(isInFront, inUse, { network }, scope)

    /** Android starts the app, or has it already, without any screen of it. */
    fun hasNoScreen() {
        inUse.value = false
        isInFront.value = false
    }

    /** The user comes to the app, which opens at once. */
    fun opens() {
        isInFront.value = true
        inUse.value = true
    }
}

/** What Android gives an app on a phone with much memory, in bytes. */
const val LARGE_HEAP = 512L * 1024 * 1024

/** What other apps shared with this one, by [does] and in a [folder]. Without one there is nothing of it. */
internal fun madeUpShares(
    does: CoroutineDispatcher,
    inUse: StateFlow<Boolean> = MutableStateFlow(true),
    folder: File = File("nowhere"),
    draws: ImageDraws = ImageDraws(),
    safe: MadeUpSafe = MadeUpSafe(),
): Shares {
    val images = ImageReads(OthersFiles(RuntimeEnvironment.getApplication()) { Others.open() })
    val disk = SharesDisk(folder, safe)
    return Shares(disk, images, does, CoroutineScope(Job() + does), inUse, draws)
}

/** The bridge of an app with these [means], on a phone whose [network] is this one. */
internal fun madeUpBridge(
    beside: CoroutineDispatcher,
    network: StateFlow<Network> = MutableStateFlow(Network.There(1)),
    means: Bridge.Means = Bridge.Means(beside, LARGE_HEAP, beside),
    shares: Shares = madeUpShares(beside),
    isIn24Hours: () -> Boolean = { true },
) = Bridge("0.1.0", network, isIn24Hours, shares, means)
