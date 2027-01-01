package dev.kauneckas.swarmed.share

import androidx.annotation.StringRes
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import dev.kauneckas.swarmed.R
import dev.kauneckas.swarmed.page.PageShare

/** Where the user gets from the line on a share that waits, by a button with these [words]. */
internal class LeadsToShare(
    @StringRes val words: Int,
    val opens: () -> Unit,
)

/**
 * Where the line above a page leads, or null if there is none. A page that knows shares asks the user where
 * it goes. Above any other, or above none, it leads to the app's own screen. While the page is just putting it
 * somewhere there is no line.
 */
@Composable
internal fun Shares.leads(page: PageShare?): LeadsToShare? {
    val waiting by waiting.collectAsState()
    val placing by placing.now.collectAsState()
    val knows = page?.let { key(it) { it.knows.collectAsState().value } }
    return when {
        waiting.first == null || placing != null -> null
        page != null && knows == true -> LeadsToShare(R.string.share_place, page::asks)
        else -> LeadsToShare(R.string.share_more, desk::opens)
    }
}
