package dev.kauneckas.swarmed.page

/** How far a host's page has come on the screen. */
internal sealed interface PageStands {
    /** It is being fetched or loaded, and has drawn nothing yet. */
    data object Comes : PageStands

    /** It is there to be seen. */
    data object Seen : PageStands

    /** It is not there to be seen, since the phone's WebView cannot show it. */
    data class Unfit(
        val why: Misfit,
    ) : PageStands

    /** It is not there to be seen for another reason, and does not come by itself or not soon. */
    enum class Not : PageStands {
        /** What has to hold before any page is loaded does not: see [Web.shutOff]. */
        NotShutOff,

        /** The host has no page for this app: see [Latest.CannotShow]. */
        NoPage,

        /** See [Latest.Unsettled]. */
        Unsettled,

        /** See [Latest.NotKept]. */
        NotKept,

        /** The page and the app have no protocol number in common, and the app is the older one. */
        AppTooOld,

        /** The same, with the host the older one. */
        HostTooOld,

        /** All of it is on the phone, and still it draws nothing. It may yet. */
        DrawsNothing,

        /** Its WebView was of no use any more again and again: see [HostView.gone]. */
        KeepsEnding,
    }
}
