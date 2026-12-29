package dev.kauneckas.swarmed.list

import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.test.SemanticsMatcher
import dev.kauneckas.swarmed.AppRule

private val aRow = SemanticsMatcher.keyIsDefined(SemanticsProperties.StateDescription)

/** What is read out of each row of the list of hosts, from the top to the bottom. */
fun AppRule.rows(): List<Pair<String, String>> =
    onAllNodes(aRow)
        .fetchSemanticsNodes()
        .sortedBy { it.positionInRoot.y }
        .map {
            val name = it.config[SemanticsProperties.ContentDescription].single()
            name to it.config[SemanticsProperties.StateDescription]
        }

/** Where each row begins, and how high it is. */
fun AppRule.places(): List<Pair<Float, Int>> =
    onAllNodes(aRow)
        .fetchSemanticsNodes()
        .map { it.positionInRoot.y to it.size.height }
        .sortedBy { it.first }
