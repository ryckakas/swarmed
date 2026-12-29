package dev.kauneckas.swarmed

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.hosts.RemovedHosts

/** The hosts that may still list the phone, though the user unpaired it. None that is still asked. */
@Composable
internal fun RemovedHosts.mayList(): List<RemovedHost> {
    val all by now.collectAsState()
    return all.filter { !it.isAsked }
}

/** The short words, for wherever the user is. What they can do is in the list of hosts. */
@Composable
internal fun List<RemovedHost>.inWords(): String =
    if (size == 1) {
        stringResource(R.string.line_may_list, shownHostName(first().name))
    } else {
        stringResource(R.string.line_some_may_list)
    }

/**
 * Says it on the app's own screen of a host that is shown, where no page is that has the line above it.
 * As the last of the words, so that it moves none of them. The button to the list is there already.
 */
@Composable
internal fun MayList(hosts: List<RemovedHost>) {
    if (hosts.isEmpty()) return
    Box(Modifier.padding(top = 12.dp)) { Body(hosts.inWords()) }
}
