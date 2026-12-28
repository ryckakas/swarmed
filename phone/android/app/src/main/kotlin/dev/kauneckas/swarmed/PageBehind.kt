package dev.kauneckas.swarmed

import dev.kauneckas.swarmed.page.PageStands
import dev.kauneckas.swarmed.page.Sight

/** What the app's own screen goes by of the page of the host that it is about. */
internal class PageBehind(
    val sight: Sight = Sight(),
    /** Null while there is no page that could be seen. */
    val stands: PageStands? = null,
    /** What the page says that a newer app would add. */
    val newer: List<String> = emptyList(),
    /** Has the page tried once more, where [stands] says that it cannot be seen. */
    val onTry: () -> Unit = {},
    /** Leads back to the page, for a user who came from it. */
    val onBack: () -> Unit = {},
)
