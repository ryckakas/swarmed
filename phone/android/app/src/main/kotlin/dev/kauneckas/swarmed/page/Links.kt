package dev.kauneckas.swarmed.page

import android.content.Intent
import androidx.core.net.toUri

/** What becomes of a link that somebody pressed, or of a page that goes elsewhere by itself. */
internal sealed interface Leads {
    /** The page loads itself again. */
    data object Reloads : Leads

    /** Out of the app, to another one. */
    class Out(
        val link: OutwardLink,
    ) : Leads

    /** Nothing happens, and the page stays as it is. */
    data object Nowhere : Leads
}

/** A link that another app is to open. Its address may hold words of the user's. */
internal sealed interface OutwardLink {
    val address: String

    /** To a website, whose [address] is as the page wrote it. */
    class Site(
        override val address: String,
    ) : OutwardLink

    /** To a mail that is not written yet, whose [address] is made here: see [mailOf]. */
    class Mail(
        override val address: String,
    ) : OutwardLink
}

/**
 * Where [address] leads, which WebView has brought into the form that every browser gives an address.
 *
 * - **Out of the app only after a touch,** since the page and what is in it can write any address, and
 *   an address can carry away what is on the screen.
 * - **Only to a website or to a new mail.** Any other kind of address leads nowhere: it would have
 *   another app do something, such as dial a number.
 * - **What goes out has a limit,** [LONGEST_LINK]: Android ends an app that hands over too much.
 * - **The page keeps loading itself again after a link within it,** which leaves a `#` and a name in
 *   its address. WebView asks here only if there is something to load, so that is no such link.
 */
internal fun leads(
    address: String,
    touched: Boolean,
): Leads {
    if (address.substringBefore('#') == "$PAGE_ADDRESS/") return Leads.Reloads
    val link = if (touched && address.length <= LONGEST_LINK) outward(address) else null
    // Measured again, since a mail's address is made anew and can have become longer.
    val goes = link != null && link.address.length <= LONGEST_LINK
    return if (goes) Leads.Out(link) else Leads.Nowhere
}

private fun outward(address: String): OutwardLink? =
    when {
        SITES.any(address::startsWith) -> siteOf(address)
        address.startsWith(MAIL) -> mailOf(address)?.let(OutwardLink::Mail)
        else -> null
    }

/** A website is one that is neither the page's nor the views', in whatever way that is written. */
private fun siteOf(address: String): OutwardLink.Site? {
    val host = address.toUri().host.orEmpty()
    val plain = host.lowercase().trimEnd('.')
    return if (plain.isEmpty() || plain in OWN) null else OutwardLink.Site(address)
}

/** What has another app open this link. Android picks which, or asks the user. */
internal fun OutwardLink.intent(): Intent =
    when (this) {
        // With the category that a browser itself asks for, only what is made to be opened by a link
        // of a page takes it.
        is OutwardLink.Site -> {
            Intent(Intent.ACTION_VIEW, address.toUri()).addCategory(Intent.CATEGORY_BROWSABLE)
        }

        // By this action only mail apps take it.
        is OutwardLink.Mail -> {
            Intent(Intent.ACTION_SENDTO, address.toUri())
        }
    }

/** How long an address may be that goes to another app. */
internal const val LONGEST_LINK = 32_000

private val SITES = listOf("https://", "http://")
private val OWN = listOf(PAGE_ADDRESS, VIEWS_ADDRESS).map { it.substringAfter("://") }
