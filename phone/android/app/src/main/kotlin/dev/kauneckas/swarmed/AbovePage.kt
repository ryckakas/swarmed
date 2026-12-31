package dev.kauneckas.swarmed

import android.content.res.Configuration
import android.content.res.Configuration.UI_MODE_NIGHT_MASK
import android.content.res.Configuration.UI_MODE_NIGHT_NO
import android.content.res.Configuration.UI_MODE_NIGHT_YES
import androidx.annotation.StringRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.core.content.ContextCompat
import dev.kauneckas.swarmed.hosts.HostColour
import dev.kauneckas.swarmed.hosts.KnownHost
import dev.kauneckas.swarmed.hosts.RemovedHost
import dev.kauneckas.swarmed.page.DraftsDisk
import dev.kauneckas.swarmed.page.HostPage
import dev.kauneckas.swarmed.page.KeptDrafts
import dev.kauneckas.swarmed.share.LeadsToShare
import dev.kauneckas.swarmed.share.ShareLine
import dev.kauneckas.swarmed.share.Shares
import dev.kauneckas.swarmed.share.leads

/** How high the strip is: all of it can be pressed. Larger text makes it higher. */
private val STRIP = 48.dp

/** The same in a [SHORT] room, where the page needs the rest more. */
private val LOW_STRIP = 32.dp

/** Room lower than this is short, such as that of a small phone on its side with the keyboard up. */
private val SHORT = 240.dp

/** The most of the room that the lines take. What has no place in that is scrolled to. */
private const val MOST_FOR_LINES = 0.4f

/** How high the line of the name is, by the size of its text. */
private val LINE = 1.2.em

/** What the app has to say above a page, beside whose it is. */
private class Lines(
    /** Where what another app shared can be put or dropped, or null if nothing of that waits. */
    val share: LeadsToShare?,
    /** The hosts that may still list the phone, though the user unpaired it. */
    val mayList: List<RemovedHost>,
    /** Of this phone, and of what became of the text that they typed on the page that is shown. */
    val toRead: List<ToRead>,
) {
    /** One that waits for the user's OK. */
    class ToRead(
        @StringRes val words: Int,
        /** They have read it. */
        val onKnown: () -> Unit,
    )

    val areNone: Boolean get() = share == null && toRead.isEmpty() && mayList.isEmpty()
}

/**
 * What the app has above a host's page. It is drawn by the app, so that no page can say that it is
 * another host's.
 *
 * - **A strip with the host's name,** once there is more than one that the page could be of. It has the
 *   page's own colour and leads to the list of hosts. The name is that of the [shown] page's own host,
 *   whatever else is known by then, and without such a page the strip is empty: the page that waits
 *   keeps its size by it.
 * - **Lines that wait for the user's OK,** and one while a share waits. They go beneath the strip, and
 *   away while the room is [SHORT]: there somebody types, and the page needs what there is.
 *
 * Without either there is nothing at all. What changes the height of it moves the page, for which
 * [Touches][dev.kauneckas.swarmed.page.Touches] looks out.
 */
@Composable
internal fun AbovePage(
    running: Running,
    shares: Shares,
    shown: HostPage?,
    around: Color,
    isSeen: Boolean,
) {
    val all by running.hosts.all.collectAsState()
    val host = shown?.itsHost(all)
    val hasStrip = (all.map { it.id } + listOfNotNull(host?.id)).distinct().size > 1
    val lines = running.linesOver(shown, shares)
    if (!hasStrip && lines.areNone) return
    val name = host?.takeIf { hasStrip }?.let { shownHostName(it.name) }
    // Behind the app's own screen it is there for nobody. As it comes TalkBack says whose page it is.
    val said =
        if (isSeen) {
            Modifier.semantics { if (name != null) paneTitle = name }
        } else {
            Modifier.clearAndSetSemantics {}
        }
    CompositionLocalProvider(LocalContentColor provides inkOn(around)) {
        InTheirRoom(
            modifier = said,
            strip = { if (hasStrip) Strip(host, around, isSeen, running.list::open) },
            lines = { if (!lines.areNone) LinesAbove(lines, isSeen, running.list::open) },
        )
    }
}

/**
 * The host that this page is of, as the user calls it now. [All][all] hosts that there are can be ahead
 * of the pages, and have it no more: then it is called as the page last heard, and never as another.
 */
@Composable
private fun HostPage.itsHost(all: List<KnownHost>): KnownHost =
    // Else the first frame with another page would still have the host of the one before.
    key(this) {
        val last by host.collectAsState()
        all.find { it.id == id } ?: last.host
    }

@Composable
private fun Running.linesOver(
    shown: HostPage?,
    shares: Shares,
): Lines {
    val anew by pages.openedAnew.collectAsState()
    val isAnew = anew != null && anew == shown?.id
    val switch = lock.switch
    val hasNoScreenLock by switch.saysNoScreenLock.collectAsState()
    val ofPhone =
        listOfNotNull(
            Lines
                .ToRead(R.string.line_no_screen_lock) { switch.knowsNoScreenLock() }
                .takeIf { hasNoScreenLock },
            Lines.ToRead(R.string.line_opened_anew, pages::knowsOpenedAnew).takeIf { isAnew },
        )
    return Lines(
        shares.leads(shown?.share),
        hosts.removed.mayList(),
        ofPhone +
            shown
                ?.ui
                ?.drafts
                ?.lines()
                .orEmpty(),
    )
}

/** Of what the phone keeps for this one host. */
@Composable
private fun KeptDrafts.lines(): List<Lines.ToRead> =
    // Else the first frame with another page would still have what is said of the one before.
    key(this) {
        val lost by disk.isLost.collectAsState()
        val keeps by disk.keeps.collectAsState()
        val unheard by onPage.isUnheard.collectAsState()
        val heldBack by onPage.isHeldBack.collectAsState()
        val knowsNotKept = {
            disk.knowsNotKept()
            onPage.knowsUnheard()
        }
        listOfNotNull(
            Lines.ToRead(R.string.line_text_lost, disk::knowsLost).takeIf { lost },
            Lines
                .ToRead(R.string.line_text_not_kept, knowsNotKept)
                .takeIf { keeps == DraftsDisk.Keeps.No || unheard },
            Lines.ToRead(R.string.line_text_held_back, onPage::knowsHeldBack).takeIf { heldBack },
        )
    }

/** By the room that there is, which the keyboard changes too, and not by which phone it is. */
@Composable
private fun InTheirRoom(
    modifier: Modifier,
    strip: @Composable () -> Unit,
    lines: @Composable () -> Unit,
) {
    Layout(contents = listOf(strip, lines), modifier = modifier) { (strips, others), given ->
        val isShort = given.maxHeight < SHORT.roundToPx()
        val least = (if (isShort) LOW_STRIP else STRIP).roundToPx().coerceAtMost(given.maxHeight)
        val wide = Constraints(minWidth = given.maxWidth, maxWidth = given.maxWidth)
        val first = strips.map { it.measure(wide.copy(minHeight = least)) }
        val most = (given.maxHeight * MOST_FOR_LINES).toInt()
        val seen = if (isShort) emptyList() else others
        val rest = seen.map { it.measure(wide.copy(maxHeight = most)) }
        val top = first.sumOf { it.height }
        layout(given.maxWidth, top + rest.sumOf { it.height }) {
            first.forEach { it.place(0, 0) }
            rest.forEach { it.place(0, top) }
        }
    }
}

/** Without a [host] it takes the same room, and has nothing in it. */
@Composable
private fun Strip(
    host: KnownHost?,
    around: Color,
    isSeen: Boolean,
    onHosts: () -> Unit,
) {
    val spoken = host?.let { spokenHostName(it.name, it.colour) }.orEmpty()
    Row(
        modifier =
            Modifier
                .leadsToTheList(isSeen, onHosts)
                .clearAndSetSemantics { contentDescription = spoken }
                .padding(horizontal = 16.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (host != null) Dot(host.colour, around)
        Text(
            text = host?.let { shownHostName(it.name) }.orEmpty(),
            modifier = Modifier.weight(1f),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            // Of its own size, since a fixed line grows otherwise than the text does.
            style = MaterialTheme.typography.titleMedium.copy(lineHeight = LINE),
        )
        if (host != null) LeadsOn()
    }
}

@Composable
private fun Modifier.leadsToTheList(
    isSeen: Boolean,
    onHosts: () -> Unit,
): Modifier =
    fillMaxWidth().clickable(
        enabled = isSeen,
        onClickLabel = stringResource(R.string.hosts_open),
        role = Role.Button,
        onClick = onHosts,
    )

/**
 * The host's colour as it stands out from what is [around] the page, which may be dark on a phone that
 * is light. The ring is for a page that has nearly that colour itself.
 */
@Composable
private fun Dot(
    colour: HostColour,
    around: Color,
) {
    val screen = LocalContext.current
    val now = LocalConfiguration.current
    val isDark = inkOn(around) == Color.White
    val seen =
        remember(colour, isDark, now) {
            val night = if (isDark) UI_MODE_NIGHT_YES else UI_MODE_NIGHT_NO
            val rest = now.uiMode and UI_MODE_NIGHT_MASK.inv()
            val suits = Configuration(now).apply { uiMode = rest or night }
            Color(ContextCompat.getColor(screen.createConfigurationContext(suits), colour.resource))
        }
    val ring = LocalContentColor.current
    Canvas(Modifier.size(20.dp)) {
        val line = 1.5.dp.toPx()
        drawCircle(color = seen, radius = 6.dp.toPx())
        drawCircle(color = ring, radius = (size.width - line) / 2, style = Stroke(line))
    }
}

/** The sign of whatever leads to the list. */
@Composable
private fun LeadsOn() {
    val colour = LocalContentColor.current
    Canvas(Modifier.size(12.dp)) {
        val line = 2.dp.toPx()
        val (left, right) = line to size.width - line
        val top = size.height * 0.3f
        val tip = Offset(size.width / 2, size.height - top)
        for (x in listOf(left, right)) {
            drawLine(colour, Offset(x, top), tip, line, StrokeCap.Round)
        }
    }
}

/** With a line right above the page while there is more to scroll to. */
@Composable
private fun LinesAbove(
    lines: Lines,
    isSeen: Boolean,
    onHosts: () -> Unit,
) {
    val scroll = rememberScrollState()
    Column {
        Column(Modifier.weight(1f, fill = false).verticalScroll(scroll)) {
            if (lines.share != null) {
                ShareLine(lines.share, LocalContentColor.current, isSeen)
            }
            if (lines.mayList.isNotEmpty()) {
                Line(
                    lines.mayList.inWords(),
                    Modifier.leadsToTheList(isSeen, onHosts),
                ) { LeadsOn() }
            }
            for (line in lines.toRead) {
                Line(stringResource(line.words), Modifier.fillMaxWidth()) {
                    OkButton(line.onKnown, LocalContentColor.current, isSeen)
                }
            }
        }
        GoesOn(scroll, LocalContentColor.current)
    }
}

/** Some words of the app's own, with what can be pressed at their [end]. */
@Composable
internal fun Line(
    text: String,
    modifier: Modifier,
    end: @Composable RowScope.() -> Unit,
) {
    Row(
        modifier = modifier.heightIn(min = STRIP).padding(horizontal = 16.dp, vertical = 4.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f), style = MaterialTheme.typography.bodyMedium)
        end()
    }
}
