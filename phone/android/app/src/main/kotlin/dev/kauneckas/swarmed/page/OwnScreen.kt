package dev.kauneckas.swarmed.page

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * Whether the user has the app's own screen open over a host's page. There is one for the whole app,
 * since the screen is the app's, whichever host it shows.
 *
 * - **It opens** as the user asks for it, on the page or beside it.
 * - **It closes** by Back, as the user chooses a host, and once a pairing is done ([HostPages] sees to
 *   that one).
 * - **Another host that is shown is no reason to close it.** After an unpairing the user is still where
 *   they pressed for that, and not on the page of a host that they did not choose.
 */
class OwnScreen {
    private val open = MutableStateFlow(false)
    val isOpen: StateFlow<Boolean> = open.asStateFlow()

    fun opens() {
        open.value = true
    }

    fun closes() {
        open.value = false
    }
}
