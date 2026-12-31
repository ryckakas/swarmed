package dev.kauneckas.swarmed.page

import dev.kauneckas.swarmed.share.Drawn
import dev.kauneckas.swarmed.share.SharedImage

/**
 * The words by which a page gets the images of a share: it asks for each at its own address, as for one of
 * its files ([Door.Shared]).
 *
 * WebView does not say whether the page asks or something in one of its frames. So each image has a word
 * that only the page is told, and that nobody can guess.
 *
 * - **A word is good for one request.** All of them go once the page is given others, once it is loaded
 *   anew, and once another host is shown or the share is no more: also for an image that is just being drawn.
 * - **They are nobody else's to know,** and in no log and in the text of no exception.
 *
 * All of it is for any thread.
 */
internal class ShareWords {
    private class Given(
        val images: MutableMap<String, SharedImage>,
        /** Whether the share is still the page's to put somewhere. */
        val isStill: () -> Boolean,
    )

    private var given: Given? = null

    /** The addresses of these [images], in their order, for as long as this [isStill] so. */
    @Synchronized
    fun opens(
        images: List<SharedImage>,
        isStill: () -> Boolean,
    ): List<String> {
        val words = images.map { SecretWords.next() }
        given = Given(words.zip(images).toMap(mutableMapOf()), isStill)
        return words.map { "$SHARED$it" }
    }

    /**
     * The image that has this [word], drawn just now, or null if the word is no good. It may take a while,
     * so it is for WebView's own threads.
     */
    fun image(word: String): Drawn? {
        val (its, image) = takes(word) ?: return null
        return image.drawn().takeIf { its.isGood() }
    }

    /** From now on there is none that is good. */
    @Synchronized
    fun goes() {
        given = null
    }

    @Synchronized
    private fun takes(word: String): Pair<Given, SharedImage>? {
        val its = given ?: return null
        return its.images.remove(word)?.let { its to it }
    }

    @Synchronized
    private fun Given.isGood() = this === given && isStill()
}
