package dev.kauneckas.swarmed.list

import androidx.activity.compose.BackHandler
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import dev.kauneckas.swarmed.Helps
import dev.kauneckas.swarmed.LinkWords
import dev.kauneckas.swarmed.Network
import dev.kauneckas.swarmed.NewerApp
import dev.kauneckas.swarmed.PageBehind
import dev.kauneckas.swarmed.Running
import dev.kauneckas.swarmed.Told
import dev.kauneckas.swarmed.TryButton
import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.keyUnreadable
import dev.kauneckas.swarmed.rememberTries
import dev.kauneckas.swarmed.triesBy
import dev.kauneckas.swarmed.words

/** The app's own screen: the list of hosts, or one host of it, or the question whether to unpair that. */
@Composable
internal fun ListScreens(
    running: Running,
    shown: Shown,
    network: Network,
    page: PageBehind,
) {
    val list = running.list
    val open by list.one.collectAsState()
    val words = shown.said(network, page)
    BackHandler(onBack = list::back)
    when (val one = open) {
        null -> {
            HostListScreen(running, shown, words, page)
        }

        else -> {
            key(one) {
                if (one.unpairing == Unpairing.Not) {
                    val its = words.takeIf { shown.host?.id == one.host.id }
                    LookedAt(one, running, its, page)
                } else {
                    UnpairScreen(one, list)
                }
            }
        }
    }
}

/**
 * Of the host that is shown it also says how the link stands, for whoever came to look for that. Above
 * it is which of the two has to be updated, which changes far less often.
 */
@Composable
private fun LookedAt(
    one: OneHost,
    running: Running,
    words: LinkWords?,
    page: PageBehind,
) {
    val list = running.list
    val tries = rememberTries(running.hosts::tryAgain)
    val all by list.all.collectAsState()
    // As it is by now. What the screen was opened with is of before.
    val host = all.find { it.id == one.host.id }
    OneHostScreen(
        one = one,
        list = list,
        notices = { if (host != null) NoticesOfHost(host, running.notices) },
        tries = {
            if (words?.helps == Helps.Trying) TryButton(tries, page.triesBy(tries), first = false)
        },
        link = {
            if (host != null) ToUpdate(host, list, words)
            if (words != null) {
                Told(words.state, words.more)
                NewerApp(page.newerOf(host))
            }
        },
    )
}

@Composable
private fun Shown.said(
    network: Network,
    page: PageBehind,
): LinkWords? =
    when (this) {
        is Shown.Loading, is Shown.Nobody -> null
        is Shown.OnHost -> words(network, page)
        is Shown.KeyUnreadable -> keyUnreadable()
    }
