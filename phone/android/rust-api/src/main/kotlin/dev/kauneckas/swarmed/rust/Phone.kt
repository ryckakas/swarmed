package dev.kauneckas.swarmed.rust

import kotlinx.coroutines.flow.Flow

/**
 * The phone, as one host knows it.
 *
 * It does one thing at a time: pairing, keeping a link, unpairing or nothing. Each call of [pair],
 * [keep], [unpair] and [close] ends what the one before it began.
 */
interface Phone {
    /**
     * Pairs with the host that shows [code], under [name]: up to where the host's user is asked, or
     * through if the host knows the phone already.
     */
    suspend fun pair(
        code: Code,
        name: String,
    ): Pair

    /**
     * Keeps a link to [host] up from now on.
     *
     * One that is not wanted yet begins [atRest]: nothing is opened and nobody is called before
     * [Kept.tryNow]. [Kept.rest] right after this may come too late for that, since a link goes on
     * by itself at once.
     */
    fun keep(
        host: Host,
        atRest: Boolean = false,
    ): Kept

    /**
     * Has [host] take this phone off its list of paired devices, and ends as [close] does. It asks
     * once, and is over within about ten seconds.
     *
     * **The app forgets the host whatever comes of it:** all this says is whether the user still has
     * to look at the list there. The host takes off the phone with this key and no other, so one that
     * was paired anew with the same host meanwhile stays.
     */
    suspend fun unpair(host: Host): Unpaired

    /**
     * Ends the connection and gives back what it used, and waits until the host has heard of it or a
     * moment is over. What [keep] gave before stands as [Standing.Stopped] from then on. The phone
     * can pair and keep again after.
     */
    suspend fun close()
}

/** What came of [Phone.unpair]. After [Broke] nobody knows, as with [NotConfirmed]. */
sealed interface Unpaired {
    /** The phone is not on the host's list of paired devices any more: the host said so. */
    data object OffTheList : Unpaired

    /**
     * Nobody knows: the host was not reached, did not answer, cannot tell now, or is too old to be
     * asked. The phone may still be on its list, where the user can take it off.
     */
    data object NotConfirmed : Unpaired
}

/**
 * A link to a host that is kept up by itself, until [end] or until the same [Phone] is asked for
 * something else. The app holds on to it: a link that nobody has any more ends too, some time later.
 *
 * What is asked after that still gets its answer: [AskFailed.NotSent], and [Standing.Stopped].
 */
interface Kept : Pushes {
    /**
     * How the link stands, from now on. It ends after [Standing.Over], [Standing.Stopped] or
     * [Broke], since nothing comes after those.
     */
    val standing: Flow<Standing>

    /**
     * That the host is found at other relays from now on, each time it says so. **The app keeps this
     * host's relays in place of those it has,** as after a scan of a host it knows. The link needs
     * nothing for it: it goes on as it is, and uses them from its next try on.
     *
     * The host that [Phone.keep] was given is no news, so nothing comes as long as its relays stay.
     * What the host said before anybody collected this comes at once, and of several changes in
     * between only the last. It ends when [standing] does.
     *
     * It may be collected anew at any time. Once a change was told, whoever does so first hears where
     * the host is now, which the app may have already. To keep that again does no harm.
     */
    val relays: Flow<RelaysTold>

    /**
     * Asks the host for something. A refusal is an [Answer] too, whose status says so.
     *
     * What only reads waits up to half a minute for a link. A call is [AskFailed.NotSent] at once
     * without one, so that nothing is done late. If a call that names a press gets no answer, this
     * asks after it for up to a minute.
     *
     * The answer is copied in [copiesOneByOne], and so is that of [cameOf].
     */
    suspend fun ask(request: Request): Asked

    /**
     * What happens on the host, from when it is collected until the link is lost. The app then
     * collects anew and has the page read everything again. It waits up to half a minute for a link
     * to begin with, and has the phone try no sooner for that: only [tryNow] does.
     *
     * A host has one such stream for each phone: a second one ends the first.
     */
    val events: Flow<Heard>

    /** Asks what came of [press], however long ago it was. That never starts it. */
    suspend fun cameOf(press: Press): CameOf

    /**
     * Has the phone look at its link now. The app calls it when it comes back to the front and when
     * the network changed, as often as there is a reason to: a link that is down is tried at once, one
     * that is up has to answer, and what began a moment ago is left alone. It is also what ends
     * [rest].
     */
    fun tryNow()

    /**
     * Ends the link with a word to the host, and tries nothing until [tryNow]. The app calls it once
     * it has left the front, where Android soon takes its network away.
     *
     * It stands as [Standing.Reaching] without a reason then. What is asked meanwhile, or was not
     * answered yet, waits for the link after that, and the time it rests does not count. Only a call
     * does not wait for one: that is [AskFailed.NotSent].
     */
    fun rest()

    /**
     * Tells the host where the phone gets its pushes, as [pushRegister] does, but **while the link
     * [rests][rest]** and over a connection of its own, which ends with it. It is for a job that runs while
     * the app is closed, and so it is not among the [Pushes].
     *
     * It begins at once, is over within about 20 seconds and is not tried again. While the link does not
     * rest, and beside another of these, it is [AskFailed.NotSent] from the start. [tryNow] ends it, as
     * does all that ends the link.
     *
     * **The link rests on whatever comes of it.** It never says so either: after [AskFailed.NotPaired] it
     * is the next try of the link that has the app forget the host.
     */
    fun pushRegisterAtRest(to: PushRegistration): RegisteringAtRest

    /** Ends the link and keeps none up any more. */
    fun end()
}

/**
 * What [Kept.pushRegisterAtRest] began. It goes on by itself, also while nobody waits for what comes of
 * it. The app holds on to it: one that nobody has any more ends as well, some time later.
 */
interface RegisteringAtRest {
    /**
     * Waits until it is over, and says what came of it. Nothing of it is open any more by then, unless
     * something ended it: then it says so at once. It may be cancelled and asked again: the answer stays.
     */
    suspend fun answered(): PushDone

    /**
     * Ends it, and nothing else. [answered] then gives [AskFailed.NotSent] as long as the host was
     * certainly not told, and else [AskFailed.NoAnswer]. Once it is over this does nothing.
     */
    fun end()
}

/** How a [Kept] link stands. After [Broke] nothing keeps it up, and the app may [Phone.keep] again. */
sealed interface Standing {
    /**
     * There is no link, and the phone tries to reach the host. With why the last try failed, or null
     * before the first has, and when a link was just lost.
     */
    data class Reaching(
        val why: ReachFailed?,
    ) : Standing

    /**
     * The host is reached.
     *
     * **This says how the link stands, and not that one was made.** A link that was lost and quickly
     * made again, to a host that says the same of itself, may stand as it did all along, and then
     * nobody is told. That a link is another one shows by [Kept.events], which end with each.
     */
    data class Up(
        val welcome: Welcome,
        /**
         * Which way the link goes. The first counts at once, another once it held for a moment. A
         * change of it alone touches nothing else: what is being asked goes on, and so do the events.
         */
        val way: Way,
    ) : Standing

    /** The phone tries no more: it is not paired any more, or the versions do not fit. */
    data class Over(
        val why: ReachFailed,
    ) : Standing

    /** The app itself has ended it. */
    data object Stopped : Standing
}

/** What a host says of where it is found. After [Broke] nothing more of it comes. */
sealed interface RelaysTold {
    /** It is the same host, with the relays it named: never without one, and each on `https`. */
    class Changed(
        val host: Host,
    ) : RelaysTold
}

/** Which way a link to a host goes. */
enum class Way {
    /** Straight to the host, over whatever network leads there. */
    Direct,

    /** Through one of the host's relays, which cannot read what it passes on. */
    Relay,
}

/** What a host says of itself once it is reached. */
data class Welcome(
    /** The host's Swarmed version, as `0.4.41`, or empty if it said none. */
    val version: String,
    /** The protocol numbers that it speaks, the newest first. The app keeps them for [Rust.fit]. */
    val speaks: List<UInt>,
    /** The fingerprint of the host's UI, or null if it has none: 64 hexadecimal digits. */
    val ui: String?,
)

/** Why a host was not reached. */
sealed interface ReachFailed {
    /** The phone was paired and was revoked. **The app forgets what it holds of the host.** */
    data object NotPaired : ReachFailed

    /** The host cannot say now. The app keeps everything. */
    data object TryAgain : ReachFailed

    /** One side has to be updated. The app keeps everything. */
    data class VersionsDoNotFit(
        val older: Side,
        /** The Swarmed version of the host, as `0.4.41`, or empty if it said none. */
        val hostVersion: String,
        /** As [Welcome.speaks]. */
        val hostSpeaks: List<UInt>,
    ) : ReachFailed

    /** The host said nothing. The app keeps everything. */
    data class NotReached(
        val how: Unreached,
    ) : ReachFailed
}

/** One of the two sides of a connection. */
enum class Side { App, Host }

/**
 * How this app and a host fit together by the protocol numbers they speak. After [Broke] nobody knows,
 * and there is nothing to be said of it.
 */
sealed interface Fit {
    /** Neither has to be updated. */
    data object Fits : Fit

    /**
     * The two work together, and stop once the other side is updated often enough: so the [older] one
     * has to be updated in time.
     */
    data class Behind(
        val older: Side,
    ) : Fit

    /** The two do not work together before the [older] one is updated. */
    data class Apart(
        val older: Side,
    ) : Fit
}

/** How far the phone came towards a host that it heard no word from. */
enum class Unreached {
    /** The phone could not open a connection of any kind. */
    Phone,

    /**
     * No relay was reached, or none was found for some seconds, so nothing is known of the host. This
     * network may not lead to the internet, or keep relays out, or the relays are down.
     */
    NoRelay,

    /**
     * A relay does not take this app's version of iroh. The app is too old for it, or with a relay of
     * one's own that one may be the older. It says nothing of the host.
     */
    RelayRefuses,

    /**
     * Nothing answered where the host should be. As long as it is not known whether a relay was
     * reached, it is this too.
     */
    NoAnswer,

    /**
     * The host is there and does not take this phone now. That is not [ReachFailed.NotPaired], since
     * a relay could say it too: the app keeps everything, and offers to pair again if it stays so.
     */
    Refused,

    /** The host connected, and then said nothing. */
    Silent,
}
