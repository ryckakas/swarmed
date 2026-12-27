package dev.kauneckas.swarmed.hosts

import dev.kauneckas.swarmed.R

/**
 * A colour that the user tells a host by. The name always stands beside it, since nobody has to see
 * colours to use the app.
 */
enum class HostColour(
    /** The colour itself, light or dark as the system is. */
    val resource: Int,
) {
    Blue(R.color.host_blue),
    Green(R.color.host_green),
    Violet(R.color.host_violet),
    Berry(R.color.host_berry),
    Grey(R.color.host_grey),
}
