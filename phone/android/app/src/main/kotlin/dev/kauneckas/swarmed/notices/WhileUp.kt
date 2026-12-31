package dev.kauneckas.swarmed.notices

import dev.kauneckas.swarmed.hosts.Shown
import dev.kauneckas.swarmed.rust.Standing
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.flow.map

/**
 * The host that is shown, once each time that its link comes up, and null as that goes or another host is
 * shown. That the user gives the host another name is none of it.
 */
@OptIn(ExperimentalCoroutinesApi::class)
internal fun Flow<Shown>.whileUp(): Flow<Shown.OnHost?> =
    map { it as? Shown.OnHost }
        .distinctUntilChanged { before, now -> before?.link === now?.link }
        .flatMapLatest { shown ->
            shown?.link?.map { shown.takeIf { _ -> it is Standing.Up } }
                ?: flowOf(null)
        }.distinctUntilChanged { before, now -> before === now }
