package dev.kauneckas.swarmed.page

/** Where a host's page is on the app's screen, which decides what it may do there. */
enum class Place {
    /** The user sees it. Whatever is for the page they see is for this one alone. */
    Seen,

    /** Its host is shown, and a screen of the app's own is over it. It can draw. */
    Behind,

    /** Another host is shown. It rests, and is the first to go when the phone's memory is short. */
    Waits,
}
