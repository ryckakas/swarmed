package dev.kauneckas.swarmed.pairing

import android.content.ClipboardManager

/** What the clipboard had when the user pressed Paste. */
sealed interface Pasted {
    class Text(
        val text: String,
    ) : Pasted {
        override fun toString(): String = "Text"
    }

    data object Empty : Pasted

    /** There is something on it, such as a picture, and no text. */
    data object NoText : Pasted
}

/**
 * Reads the clipboard, which happens only when the user pressed Paste: Android tells them each time.
 *
 * It takes text alone. `coerceToText` would open whatever address another app put there.
 */
internal fun ClipboardManager.pasted(): Pasted {
    val clip = primaryClip ?: return Pasted.Empty
    val texts = (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).text }
    val text = texts.firstOrNull(CharSequence::isNotBlank)
    return when {
        clip.itemCount == 0 -> Pasted.Empty
        text == null -> Pasted.NoText
        else -> Pasted.Text(text.toString())
    }
}
