package dev.kauneckas.swarmed.share

/** What another app shared and the phone keeps. It has nothing of what is in it, only of what kind it is. */
internal class Share(
    /** Another for each that the phone keeps at the same time, and higher for each that comes later. */
    val number: Long,
    val hasText: Boolean,
    val images: Int,
    /** What of it was left out as it came. */
    val missed: Missed,
    /** Whether a page was given it before, so that it may have been put somewhere already. */
    val isAgain: Boolean,
) {
    /** The same, once a page was given it. */
    fun isNowGiven() = Share(number, hasText, images, missed, isAgain = true)
}

/** What was left out of a share, and why. */
internal data class Missed(
    /** Whether there was a text of more than [LONGEST_TEXT] characters. */
    val hasLongText: Boolean = false,
    /** How many images there were beyond the most that are taken at once. */
    val tooMany: Int = 0,
    val tooLarge: Int = 0,
    val unread: Int = 0,
) {
    val isNone: Boolean get() = this == Missed()
}

/** What the user has to know of a share that is just over. It is said once. */
internal sealed interface Said {
    /** Some of it is there, and the rest was [missed]. */
    class NotAll(
        val missed: Missed,
    ) : Said

    /** Nothing of it is there. Without anything that was [missed] there was nothing that the app takes. */
    class Nothing(
        val missed: Missed,
    ) : Said

    /** The phone could not keep it, as when it is full, and nothing of it is there. */
    data object NotKept : Said
}
