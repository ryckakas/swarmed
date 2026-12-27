package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.R

/**
 * A colour that the user tells a host by. The name always stands beside it, since nobody has to see
 * colours to use the app.
 */
enum class HostColour(
    /** What a host's file calls it, which never changes. */
    internal val word: String,
    /** The colour itself, light or dark as the system is. */
    val resource: Int,
) {
    Blue("blue", R.color.host_blue),
    Green("green", R.color.host_green),
    Violet("violet", R.color.host_violet),
    Berry("berry", R.color.host_berry),
    Grey("grey", R.color.host_grey),
}
