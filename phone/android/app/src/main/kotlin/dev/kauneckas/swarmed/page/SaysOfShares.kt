package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.share.Share

/** What the app says to a page of what other apps shared, beside all else that it says ([AppSays]). */
internal object SaysOfShares {
    /** That this [share] waits, and of what kind it is. Nothing of what is in it is among that. */
    fun waits(share: Share): String =
        message("share") {
            name("share").value(share.number)
            name("text").value(share.hasText)
            name("images").value(share.images)
            name("again").value(share.isAgain)
        }

    /** What is in it, once the user chose where it goes: its [text], and where its [images] are. */
    fun content(
        share: Long,
        text: String?,
        images: List<String>,
    ): String =
        message("share-content", text?.length ?: 0) {
            name("share").value(share)
            if (text != null) name("text").value(text)
            name("images").beginArray()
            images.forEach(::value)
            endArray()
        }

    /** That it is not there any more, or not for this page. */
    fun gone(share: Long): String = message("share-gone") { name("share").value(share) }
}
