<script setup lang="ts">
import { readCalendar } from '../model/calendar'
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'

import { boundedInteger, isRecord, safeCount } from '../model/live'
import { LiveClient, type Action, type StreamLike } from '../model/liveClient'
import ProfilerPanel from './ProfilerPanel.vue'
import RawDump from './RawDump.vue'
import { dumpBytes } from '../model/rawDump'
import { pageCollection } from '../model/pagination'
import LabTileMap from './LabTileMap.vue'
import { parseTileWorld } from '../model/tileWorld'
import type { LocalFetcher } from '../model/localMap'
import type { LocalPositionsFetcher } from '../model/localPositions'
import ScheduledWorkPanel from './ScheduledWorkPanel.vue'
import InstitutionsPanel from './InstitutionsPanel.vue'
import HostControls from './HostControls.vue'
import {
  LAB_KINDS, isLabKind, resolveHostCommands,
  type ConfigurationRevisionPayload, type HostPayload,
} from '../model/hostCommands'
import { CANONICAL_QUANTITY_SCALE } from '../model/quantity'
import { personDisplayName } from '../model/personNames'
import { focusSectionForEvent } from '../model/institutions'
import type { ScheduledWorkEventView } from '../model/projections'
import LiveTopBar from './LiveTopBar.vue'
import LiveTabs from './LiveTabs.vue'
import LiveRuntimeMenu from './LiveRuntimeMenu.vue'
import CursorFilterToggle from './CursorFilterToggle.vue'
import OverviewTab from './OverviewTab.vue'
import PeopleTab from './PeopleTab.vue'
import EconomyTab from './EconomyTab.vue'
import EventsTab from './EventsTab.vue'
import MapTab from './MapTab.vue'
import TuningTab from './TuningTab.vue'
import ConfigurationTab from './ConfigurationTab.vue'
import { parseViewHash, resolveShortcut, viewHash, type LiveTab } from '../model/liveView'
import {
  cursorCountText,
  cursorWindowNotice,
  moveCursor,
  recordedTicks,
  stepCursor,
  tabCursorCounts,
} from '../model/tickCursor'
import {
  NO_SELECTION,
  clearOnEscape,
  selectPerson,
  selectTile,
  selectionIntentForPerson,
  type MapSelection,
  type SelectionIntent,
} from '../model/mapSelection'
import { clampStep, parseStepText } from '../model/playback'
import { mergeEvents, type EventQuery } from '../model/eventTimelineHistory'
import { CursorHistory } from '../model/tickCursorHistory'
import {
  METRIC_WINDOW_TICKS,
  initialMetricRead,
  metricWindow,
  readMetrics,
  type MetricReadState,
} from '../model/metrics'

const revision = ref(0)
let mounted = true
const client = new LiveClient({
  fetch: (input, init) => fetch(input, init),
  stream: () => new EventSource('/api/v1/stream') as unknown as StreamLike,
  changed: publish,
})
function currentView() {
  return { snapshot: client.snapshot, error: client.error, notice: client.notice, connected: client.connected,
    streamConnected: client.streamConnected, pending: client.pending, loading: client.loading,
    canControl: client.canControl, commands: client.commands }
}
const view = shallowRef(currentView())
function publish(): void {
  if (!mounted) return
  const changedSnapshot = view.value.snapshot !== client.snapshot
  const render = changedSnapshot ? client.browser.begin() : undefined
  view.value = currentView()
  revision.value++
  if (render !== undefined) void nextTick().then(() => {
    if (!mounted) return
    client.browser.finish('render', render)
    revision.value++
  })
}

const ticks = ref('10')
const speed = ref('1')
const seed = ref('42011')
const population = ref('30')
const confirmReset = ref(false)
const resetMenuOpen = ref(false)
const resetKind = ref('')
const hostError = ref<string | null>(null)
const tuningError = ref<string | null>(null)
const configurationError = ref<string | null>(null)
const localError = ref<string | null>(null)
const eventFilter = ref('')
const section = ref('people')
const page = ref(0)
const integerInput = (value: string) => /^\d+$/.test(value) ? Number(value) : NaN
const ticksValid = computed(() => boundedInteger(integerInput(ticks.value), 1, 100))
const speedValid = computed(() => boundedInteger(integerInput(speed.value), 1, 20))
const seedValid = computed(() => boundedInteger(integerInput(seed.value), 0, 0xffff_ffff))
const populationValid = computed(() => boundedInteger(integerInput(population.value), 1, Number.MAX_SAFE_INTEGER))
const hostCommands = computed(() => resolveHostCommands(view.value.commands, view.value.snapshot?.events ?? []))
const hostPeople = computed(() => {
  const people = view.value.snapshot?.world.people
  if (!isRecord(people)) return []
  return Object.entries(people).filter(([id]) => /^\d+$/.test(id)).map(([id, person]) => ({
    id: Number(id), label: `${id} · ${personDisplayName(id, isRecord(person) ? person.name : undefined)}`,
  }))
})
const sections = computed(() => Object.keys(view.value.snapshot?.world ?? {}))
const inspected = computed(() => view.value.snapshot?.world[section.value])
const inspectedPage = computed(() => pageCollection(inspected.value, page.value))
/**
 * The Debug tab's collapsed dumps state their own size. The byte count is the
 * UTF-8 length of the exact text the disclosure renders and copies, so it never
 * drifts from what is on screen, and an absent section is empty (0 bytes), not
 * an invented size.
 */
const worldDump = computed(() => (inspected.value === undefined ? '' : JSON.stringify(inspected.value, null, 2)))
const worldDumpBytes = computed(() => dumpBytes(worldDump.value))
const eventsDump = computed(() => JSON.stringify(view.value.snapshot?.events ?? [], null, 2))
const eventsDumpBytes = computed(() => dumpBytes(eventsDump.value))
const tileMap = computed(() => {
  const raw = view.value.snapshot?.scenario.map
  if (raw === undefined || raw === null) return { map: undefined, error: undefined }
  try { return { map: parseTileWorld(raw), error: undefined } }
  catch (cause) { return { map: undefined, error: cause instanceof Error ? cause.message : String(cause) } }
})
watch(section, () => { page.value = 0 })
watch(() => view.value.snapshot?.instance_id, () => {
  const people = view.value.snapshot?.world.people
  if (isRecord(people)) population.value = String(Object.keys(people).length)
})
const events = computed(() => {
  const filter = eventFilter.value.trim().toLowerCase()
  return (view.value.snapshot?.events ?? []).filter((event) => !filter || JSON.stringify(event).toLowerCase().includes(filter))
})

/** The Events tab reads the raw window; filters and the causal walk are its own. */
const eventsView = computed(() => ({
  events: mergedEvents.value,
  people: hostPeople.value,
}))

// ---------------------------------------------------------------------------
// Navigation: the active tab and the shared selection live in the URL hash, so
// a reload or a pasted link reopens the same view. The hash is the only source
// of truth for the tab; the shell never invents a second copy.
// ---------------------------------------------------------------------------
const initialView = parseViewHash(window.location.hash)
const tab = ref<LiveTab>(initialView.tab)
/** One shared selection: a person or a tile, never both, mirrored in the hash. */
const selection = ref<MapSelection>({ person: initialView.person, tile: initialView.tile ?? null })
const cursorTick = ref<number | null>(initialView.tick)
/**
 * "Only records at cursor" for Economy, Institutions and Events. It lives in the
 * URL hash like the tab and the cursor, and it can only be on while a cursor is
 * set: clearing the cursor turns it off, so a stale filter can never hide rows
 * the operator cannot explain.
 */
const onlyAtCursor = ref(initialView.onlyAtCursor === true && initialView.tick !== null)
watch(cursorTick, (tick) => { if (tick === null) onlyAtCursor.value = false })
/** Ticks with a recorded event in the snapshot's window; `[`/`]` use these. */
const cursorTicks = computed(() => recordedTicks(view.value.snapshot?.events ?? []))
/**
 * The oldest tick the returned event window still carries. A cursor before it
 * has no records *here*: every count says so instead of reporting zero.
 */
const eventWindowMin = computed(() => cursorTicks.value[0] ?? null)
const windowNotice = computed(() => cursorWindowNotice(cursorTick.value, eventWindowMin.value))

/**
 * The cursor tick's real records when it predates the snapshot window. The read
 * is a GET, cached per (instance, tick); `tickCursorHistory` owns the state, the
 * boundary notice and the count phrase's window.
 */
const readEvents = (query: EventQuery) => client.events(query)
const readCauses = (id: number, depth?: number) => client.causes(id, depth)
/** The quadrant's on-demand local grid; a snapshot with no map reads nothing. */
const readLocalMap: LocalFetcher = (region) => {
  const map = tileMap.value.map
  return map === undefined
    ? Promise.resolve({ ok: false, error: 'This snapshot records no map document' })
    : client.localMap(region, map)
}
/** The quadrant's on-demand local positions; a snapshot with no map reads nothing. */
const readLocalPositions: LocalPositionsFetcher = (region, tick) => {
  const map = tileMap.value.map
  return map === undefined
    ? Promise.resolve({ ok: false, error: 'This snapshot records no map document' })
    : client.localPositions(region, map, tick)
}
const cursorHistory = new CursorHistory({
  fetcher: readEvents,
  cursorTick,
  windowNotice,
  windowMinTick: eventWindowMin,
  instanceId: computed(() => view.value.snapshot?.instance_id ?? null),
})
/** The snapshot window widened by the cursor tick's records, when they were read. */
const mergedEvents = computed<readonly unknown[]>(() => mergeEvents(cursorHistory.events.value, view.value.snapshot?.events ?? []))
const cursorNotice = computed(() => cursorHistory.notice.value)
const countWindowMin = computed(() => cursorHistory.countWindowMin.value)
/** Oldest id the snapshot's own window carries: the "load older" boundary. */
const eventWindowFirst = computed(() => {
  const first = view.value.snapshot?.events[0]
  return isRecord(first) && safeCount(first.id) ? first.id : null
})
/** Per-tab counts, so the cursor's reach is visible without scrolling. */
const cursorCounts = computed(() => tabCursorCounts(
  view.value.snapshot?.world ?? {},
  mergedEvents.value,
  cursorTick.value,
))

/**
 * The Overview trends read the server's retained aggregate ring, never a series
 * the browser accumulated. A whole-tick advance or a new instance re-reads; a
 * stale answer from an earlier request is dropped instead of overwriting a newer
 * window.
 */
const metricRead = shallowRef<MetricReadState>(initialMetricRead())
let metricGeneration = 0
async function refreshMetrics(): Promise<void> {
  const snapshot = view.value.snapshot
  if (snapshot === null) return
  const generation = ++metricGeneration
  metricRead.value = { status: 'loading', page: metricRead.value.page, error: null }
  const state = await readMetrics(
    (query) => client.metrics(query),
    { ...metricWindow(snapshot.tick, METRIC_WINDOW_TICKS), series: ['population', 'independents', 'active_crises', 'leaderless_institutions', 'needs'] },
  )
  if (!mounted || generation !== metricGeneration) return
  metricRead.value = state
}
watch(
  [() => view.value.snapshot?.instance_id, () => view.value.snapshot?.tick],
  () => { void refreshMetrics() },
)

function syncHash(): void {
  const next = viewHash({ tab: tab.value, person: selection.value.person,
    tick: cursorTick.value, tile: selection.value.tile, onlyAtCursor: onlyAtCursor.value })
  if (window.location.hash !== next) window.history.replaceState(null, '', `${window.location.pathname}${window.location.search}${next}`)
}

function selectTab(next: LiveTab): void {
  if (tab.value === next) return
  tab.value = next
  syncHash()
  // Tabs replace their panel, so focus follows the change to the new heading.
  void nextTick(() => {
    const heading = document.getElementById(`panel-${next}-heading`)
    if (heading) heading.focus()
  })
}

function onHashChange(): void {
  const parsed = parseViewHash(window.location.hash)
  tab.value = parsed.tab
  selection.value = { person: parsed.person, tile: parsed.tile ?? null }
  cursorTick.value = parsed.tick
  onlyAtCursor.value = parsed.onlyAtCursor === true
}

watch([tab, selection, cursorTick, onlyAtCursor], syncHash)
watch(() => selection.value.person, (person) => {
  if (person !== null && tab.value !== 'map' && tab.value !== 'people') tab.value = 'people'
})

/** Apply one map/inspector intent. The intent carries no command payload. */
function applySelection(intent: SelectionIntent): void {
  if (intent.kind === 'clear') { selection.value = NO_SELECTION; return }
  if (intent.kind === 'select-person') { selection.value = selectPerson(intent.person); return }
  selection.value = selectTile(intent.tile)
}

function onKeydown(event: KeyboardEvent): void {
  // Escape clears the shared selection; it never submits anything.
  const cleared = clearOnEscape(event.key, selection.value)
  if (cleared !== selection.value) { selection.value = cleared; return }
  const shortcut = resolveShortcut(event as unknown as Parameters<typeof resolveShortcut>[0])
  if (shortcut === null) return
  event.preventDefault()
  if (shortcut.kind === 'tab') { selectTab(shortcut.tab); return }
  if (shortcut.kind === 'cursor') {
    cursorTick.value = moveCursor(cursorTick.value, cursorTicks.value, shortcut.direction)
    return
  }
  if (shortcut.kind === 'cursor-step') {
    // Presentation only: one tick at a time inside 0..current tick, no request.
    cursorTick.value = stepCursor(cursorTick.value, shortcut.ticks, view.value.snapshot?.tick ?? null)
    return
  }
  if (!view.value.snapshot) return
  if (shortcut.kind === 'toggle') {
    void act(view.value.snapshot.running ? 'pause' : 'start')
    return
  }
  if (shortcut.kind === 'step') void act('step', { ticks: shortcut.ticks })
}

const topBar = computed(() => {
  const snapshot = view.value.snapshot
  return {
    scenarioTitle: snapshot?.scenario.title ?? 'FDE Live Simulation Lab',
    running: snapshot?.running ?? false,
    tick: snapshot?.tick ?? 0,
    stateVersion: snapshot?.state_version ?? 0,
    speed: snapshot?.speed_ticks_per_second ?? 1,
    canControl: view.value.canControl,
    pending: view.value.pending,
    connected: view.value.connected,
    streamConnected: view.value.streamConnected,
    stale: Boolean(view.value.error),
    day: null,
    hour: null,
    step: parseStepText(ticks.value) ?? clampStep(integerInput(ticks.value) || 1),
  }
})

async function act(action: Action, fields: Record<string, unknown> = {}): Promise<void> {
  localError.value = null
  hostError.value = null
  confirmReset.value = false
  try { await client.act(action, fields) }
  catch (error) { localError.value = error instanceof Error ? error.message : String(error) }
}

async function togglePlayback(): Promise<void> {
  if (!view.value.snapshot) return
  await act(view.value.snapshot.running ? 'pause' : 'start')
}

async function setSpeed(value: number): Promise<void> {
  speed.value = String(value)
  await act('speed', { ticks_per_second: value })
}

async function stepTicks(count: number): Promise<void> {
  await act('step', { ticks: clampStep(count) })
}

async function submitHost(payload: HostPayload): Promise<void> {
  localError.value = null
  hostError.value = null
  confirmReset.value = false
  try {
    await client.command(payload)
    hostError.value = client.error
  } catch (error) { localError.value = error instanceof Error ? error.message : String(error) }
}

async function submitTuning(changes: Record<string, number>): Promise<void> {
  localError.value = null
  tuningError.value = null
  confirmReset.value = false
  try {
    await client.tune(changes)
    tuningError.value = client.error
  } catch (error) { tuningError.value = error instanceof Error ? error.message : String(error) }
}

/** Queue one audited configuration revision; the runtime decides its outcome. */
async function submitConfiguration(payload: ConfigurationRevisionPayload): Promise<void> {
  localError.value = null
  configurationError.value = null
  confirmReset.value = false
  try {
    await client.command(payload)
    configurationError.value = client.error
  } catch (error) { configurationError.value = error instanceof Error ? error.message : String(error) }
}

function resnapshot(): void {
  localError.value = null
  void client.refresh()
}

/**
 * Selecting a justice, command or institutions event points the existing raw
 * World inspector at the section the event actually recorded changes in. The
 * source is the recorded effect paths, then the rule or command payload kind;
 * it never fabricates a section the snapshot lacks, and an event that changed
 * no inspected field selects nothing instead of guessing one.
 */
function focusScheduledEvent(selected: ScheduledWorkEventView): void {
  const target = focusSectionForEvent(selected, sections.value)
  if (target === null) return
  section.value = target
  page.value = 0
}

/** Clicking an event selects the entities it involves and its tick, nowhere else. */
function selectEventEntities(personIds: readonly number[]): void {
  if (personIds.length === 0) return
  applySelection(selectionIntentForPerson(personIds[0] ?? null))
}

function exportDiagnostics(): void {
  if (!view.value.snapshot) return
  const snapshot = view.value.snapshot
  const blob = new Blob([JSON.stringify({ schema_version: 1, diagnostic_only: true,
    instance_id: snapshot.instance_id, state_version: snapshot.state_version, tick: snapshot.tick,
    state_hash: snapshot.state_hash, profiler: snapshot.profiler,
    ...(snapshot.transport_profiler === undefined ? {} : { transport_profiler: snapshot.transport_profiler }),
    browser: { enabled: client.browser.enabled, capacity: 256, dropped: client.browser.dropped,
      samples: client.browser.samples } }, null, 2)], { type: 'application/json' })
  const url = URL.createObjectURL(blob)
  const link = document.createElement('a')
  link.href = url
  link.download = 'fde-live-diagnostics.json'
  link.click()
  URL.revokeObjectURL(url)
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('hashchange', onHashChange)
  // A hash can carry the filter without a cursor (an edited link); the filter is
  // unusable then, so drop it instead of showing a state the UI cannot honour.
  if (initialView.onlyAtCursor === true && cursorTick.value === null) syncHash()
  client.start()
})
onUnmounted(() => {
  mounted = false
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('hashchange', onHashChange)
  client.dispose()
})
</script>

<template>
  <a class="skip-link" href="#live-main">Skip to live simulation</a>
  <div class="shell live">
    <nav class="mode" aria-label="Viewer mode">
      <strong class="badge">LIVE SIMULATION</strong> · <a href="?mode=replay">Read-only scripted replay</a>
    </nav>
    <LiveTopBar :view="topBar" :scenario="view.snapshot?.scenario" :cursor-tick="cursorTick" :cursor-notice="cursorNotice"
      @select-tick="cursorTick = $event"
      @toggle="togglePlayback" @step="stepTicks"
      @update:step="ticks = String($event)" @speed="setSpeed" />
    <p class="shortcut-hint">
      <kbd>[</kbd> <kbd>]</kbd> jump between ticks with recorded events ·
      <kbd>Shift</kbd>+<kbd>[</kbd> <kbd>Shift</kbd>+<kbd>]</kbd> step the cursor one tick
      anywhere in 0–current tick · <kbd>.</kbd> steps one simulation tick.
    </p>
    <div v-if="view.error || localError" class="error" role="alert">
      <p>{{ view.error ?? localError }}</p><p>Controls disabled on connection/protocol error. Mutations are never retried automatically.</p>
    </div>
    <p v-if="view.notice" role="status">{{ view.notice }}</p>
    <button class="reconnect" :disabled="view.loading || view.pending" @click="resnapshot">Reconnect / fetch authoritative snapshot</button>
    <LiveTabs :tab="tab" @select="selectTab" />
    <p class="mode__hint">
      Rust owns simulation state. This browser inspects snapshots and submits explicit runtime controls; it never runs domain decisions.
      The active tab and selection live in the URL hash.
    </p>
    <template v-if="view.snapshot">
      <main id="live-main">
        <section v-show="tab === 'overview'" id="panel-overview" role="tabpanel"
          aria-labelledby="panel-overview-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-overview-heading" tabindex="-1">{{ view.snapshot.scenario.title }}</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.overview, cursorTick, countWindowMin) }}
          </p>
          <OverviewTab :world="view.snapshot.world" :events="view.snapshot.events"
            :quantity-scale="CANONICAL_QUANTITY_SCALE" :snapshot="view.snapshot"
            :commands="hostCommands" :cursor-tick="cursorTick" :metrics="metricRead"
            @select-tick="cursorTick = $event" />
        </section>

        <section v-show="tab === 'map'" id="panel-map" role="tabpanel"
          aria-labelledby="panel-map-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-map-heading" tabindex="-1">World map and inspector</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.map, cursorTick, countWindowMin) }}
          </p>
          <MapTab :map="tileMap.map" :map-error="tileMap.error" :world="view.snapshot.world"
            :events="mergedEvents" :quantity-scale="CANONICAL_QUANTITY_SCALE"
            :instance-id="view.snapshot.instance_id" :selected-person="selection.person"
            :selected-tile="selection.tile" :cursor-tick="cursorTick" :load-events="readEvents"
            :load-local="readLocalMap" :load-positions="readLocalPositions"
            :current-tick="view.snapshot.tick" :running="view.snapshot.running"
            :speed-ticks-per-second="view.snapshot.speed_ticks_per_second"
            @intent="applySelection" />
        </section>

        <section v-show="tab === 'people'" id="panel-people" role="tabpanel"
          aria-labelledby="panel-people-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-people-heading" tabindex="-1">People</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.people, cursorTick, countWindowMin) }}
          </p>
          <PeopleTab :world="view.snapshot.world" :events="view.snapshot.events"
            :quantity-scale="CANONICAL_QUANTITY_SCALE" :selected-person="selection.person"
            @select-person="applySelection(selectionIntentForPerson($event))" />
        </section>

        <section v-show="tab === 'economy'" id="panel-economy" role="tabpanel"
          aria-labelledby="panel-economy-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-economy-heading" tabindex="-1">Economy</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.economy, cursorTick, countWindowMin) }}
          </p>
          <CursorFilterToggle v-model="onlyAtCursor" :cursor="cursorTick" :cursor-notice="cursorNotice" />
          <EconomyTab
            :world="view.snapshot.world"
            :events="mergedEvents"
            :regime-state="view.snapshot.scenario.regime_state"
            :quantity-scale="CANONICAL_QUANTITY_SCALE"
            :cursor-tick="cursorTick"
            :cursor-notice="cursorNotice"
            :only-at-cursor="onlyAtCursor"
            @select-tick="cursorTick = $event"
            @select-event="focusScheduledEvent"
          />
        </section>

        <section v-show="tab === 'institutions'" id="panel-institutions" role="tabpanel"
          aria-labelledby="panel-institutions-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-institutions-heading" tabindex="-1">Institutions</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.institutions, cursorTick, countWindowMin) }}
          </p>
          <CursorFilterToggle v-model="onlyAtCursor" :cursor="cursorTick" :cursor-notice="cursorNotice" />
          <InstitutionsPanel
            :world="view.snapshot.world"
            :events="mergedEvents"
            :cursor-tick="cursorTick"
            :cursor-notice="cursorNotice"
            :only-at-cursor="onlyAtCursor"
            @select-tick="cursorTick = $event"
            @select-event="focusScheduledEvent"
          />
          <ScheduledWorkPanel
            :world="view.snapshot.world"
            :events="mergedEvents"
            :quantity-scale="CANONICAL_QUANTITY_SCALE"
            :cursor-tick="cursorTick"
            :cursor-notice="cursorNotice"
            :only-at-cursor="onlyAtCursor"
            @select-tick="cursorTick = $event"
            @select-event="focusScheduledEvent"
          />
        </section>

        <section v-show="tab === 'events'" id="panel-events" role="tabpanel"
          aria-labelledby="panel-events-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-events-heading" tabindex="-1">Events and causality</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.events, cursorTick, countWindowMin) }}
          </p>
          <CursorFilterToggle v-model="onlyAtCursor" :cursor="cursorTick" :cursor-notice="cursorNotice" />
          <EventsTab :model="eventsView" :cursor-tick="cursorTick" :cursor-notice="cursorNotice"
            :only-at-cursor="onlyAtCursor" :history-base-id="eventWindowFirst"
            :instance-id="view.snapshot.instance_id" :load-events="readEvents" :load-causes="readCauses"
            :calendar="readCalendar(view.snapshot.scenario)"
            @select-tick="cursorTick = $event" @select-entities="selectEventEntities" />
        </section>

        <section v-show="tab === 'debug'" id="panel-debug" role="tabpanel"
          aria-labelledby="panel-debug-heading" class="panel-wrap" tabindex="-1">
          <h1 id="panel-debug-heading" tabindex="-1">Debug</h1>
          <p v-if="cursorTick !== null" class="cursor-count" role="status">
            {{ cursorCountText(cursorCounts.debug, cursorTick, countWindowMin) }}
          </p>
          <p class="identity">
            Instance <span class="mono">{{ view.snapshot.instance_id }}</span> ·
            state hash <span class="mono">{{ view.snapshot.state_hash }}</span> ·
            version {{ view.snapshot.state_version }} · seed {{ view.snapshot.seed }} ·
            World schema {{ view.snapshot.world.schema_version }}
          </p>
          <p class="identity">
            Event window: {{ view.snapshot.events.length }} returned record(s);
            the server window is not complete history.
          </p>

          <LiveRuntimeMenu
            :can-control="view.canControl"
            :seed="seed" :population="population" :kind="resetKind"
            :open="resetMenuOpen" :confirming="confirmReset"
            @update:seed="seed = $event" @update:population="population = $event"
            @update:kind="resetKind = $event" @update:open="resetMenuOpen = $event"
            @update:confirming="confirmReset = $event"
            @confirm="act('reset', { seed: integerInput(seed), population: integerInput(population), ...(isLabKind(resetKind) ? { kind: resetKind } : {}) })"
          />

          <details class="group">
            <summary>
              Scenario tuning · validated revisions
              <span class="group__hint">Bounded steppers, presets and the audited revision diff</span>
            </summary>
            <TuningTab :can-control="view.canControl" :tuning="view.snapshot.tuning"
              :commands="hostCommands" :error="tuningError" @submit="submitTuning" />
          </details>

          <details class="group">
            <summary>
              Scenario configuration · audited revisions
              <span class="group__hint">Travel policy, planner and prices described by the runtime</span>
            </summary>
            <ConfigurationTab :can-control="view.canControl"
              :configuration="view.snapshot.scenario.configuration"
              :commands="hostCommands" :error="configurationError" @submit="submitConfiguration" />
          </details>

          <details class="group">
            <summary>
              Host commands · audited requests
              <span class="group__hint">Resupply, status, justice, routes, travel and contracts</span>
            </summary>
            <HostControls
              :can-control="view.canControl"
              :tick="view.snapshot.tick"
              :quantity-scale="CANONICAL_QUANTITY_SCALE"
              :people="hostPeople"
              :commands="hostCommands"
              :error="hostError"
              @submit="submitHost"
            />
          </details>

          <RawDump name="Authoritative World · read-only state inspector"
            :records="inspectedPage?.total ?? null" :bytes="worldDumpBytes" :text="worldDump">
            <p>Raw serialized fields, integer quantities as recorded (not rescaled). Missing data is unknown, not zero. No inferred patrol potential or invented map.</p>
            <label>World section <select v-model="section"><option v-for="name in sections" :key="name" :value="name">{{ name }}</option></select></label>
            <p v-if="inspected === undefined">Unknown: this World does not include {{ section }}.</p>
            <template v-else-if="inspectedPage">
              <p>{{ inspectedPage.total }} recorded entries · page {{ inspectedPage.page + 1 }} / {{ inspectedPage.pages }}</p>
              <button :disabled="inspectedPage.page === 0" @click="page = inspectedPage!.page - 1">Previous page</button>
              <button :disabled="inspectedPage.page + 1 === inspectedPage.pages" @click="page = inspectedPage!.page + 1">Next page</button>
              <p v-if="inspectedPage.total === 0">Recorded empty collection.</p>
              <details v-for="[id, value] in inspectedPage.entries" :key="id"><summary>{{ id }}</summary><pre>{{ JSON.stringify(value, null, 2) }}</pre></details>
            </template>
            <pre v-else>{{ worldDump }}</pre>
          </RawDump>

          <RawDump name="Raw recorded events" :records="view.snapshot.events.length"
            :bytes="eventsDumpBytes" :text="eventsDump">
            <p>Only server-provided records. Inputs, effects, causes and rules are shown exactly when present; no retrospective explanation is fabricated.</p>
            <label>Filter recorded JSON (person, tick, rule or cause ID) <input v-model="eventFilter" type="search"></label>
            <p>{{ events.length }} matching / {{ view.snapshot.events.length }} returned events. This view does not claim the server window is complete history.</p>
            <details v-for="(event, index) in events" :key="index"><summary>Recorded event {{ index + 1 }}</summary><pre>{{ JSON.stringify(event, null, 2) }}</pre></details>
          </RawDump>

          <details class="group">
            <summary>
              Optional profiler · noncanonical diagnostics
              <span class="group__hint">
                {{ view.snapshot.profiler.retained }} retained engine sample(s);
                collection {{ view.snapshot.profiler.enabled ? 'enabled' : 'disabled' }}
              </span>
            </summary>
            <ProfilerPanel :profile="view.snapshot.profiler" :browser="client.browser" :revision="revision"
              :transport-profile="view.snapshot.transport_profiler"
              :disabled="!view.canControl" @toggle="act('profiler', { enabled: $event })"
              @reset="act('profiler/reset')" @export="exportDiagnostics" />
          </details>
        </section>
      </main>
    </template>
    <p v-else>No validated live state yet. The backend must provide /api/v1/simulation/state (schema 1, World schema 12) on this origin.</p>
  </div>
</template>

<style scoped>
.live { overflow-wrap: anywhere; }
.mode { display: flex; flex-wrap: wrap; gap: 0.35rem; align-items: baseline; font-size: 0.82rem; }
.mode__hint { font-size: 0.74rem; color: var(--ink-muted); }
/* The cursor keys are keyboard-only, so the shell names them where the cursor
   controls are: brackets jump, shift+brackets step one tick. */
.shortcut-hint { font-size: 0.72rem; color: var(--ink-muted); }
.shortcut-hint kbd {
  font-family: var(--mono);
  font-size: 0.68rem;
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 0 0.2rem;
}
.badge { color: var(--teal-300); }
.identity { font-family: var(--mono); font-size: 0.8rem; color: var(--ink-soft); overflow-wrap: anywhere; }
.cursor-count {
  font-size: 0.78rem;
  color: var(--ink-muted);
  border-left: 2px solid var(--teal-400);
  padding-left: 0.5rem;
}
.panel-wrap { display: grid; gap: 1.1rem; min-width: 0; }
/* Grid children default to min-width:auto; a wide child must scroll inside
   itself rather than widen the page (no horizontal scroll from 390 px up). */
.panel-wrap > * { min-width: 0; }
.panel-wrap > h1 { font-size: 1rem; letter-spacing: 0.02em; }
.panel-wrap > h1:focus-visible { box-shadow: var(--focus-ring); border-radius: var(--radius-sm); }
.error { padding: 0.8rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
.reconnect { justify-self: start; }
pre { max-height: 30rem; overflow: auto; font-size: 0.8rem; }
/* A Debug group and a raw dump are disclosures: collapsed by default, so the
   tab offers its controls and dumps instead of rendering them all at once. */
.group {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--surface-panel);
  padding: 0.45rem 0.65rem;
  min-width: 0;
}
.group > summary {
  cursor: pointer;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem 0.7rem;
  font-weight: 620;
  list-style-position: inside;
}
.group__hint { font-weight: 400; font-size: 0.74rem; color: var(--ink-muted); }
details:not(.group, .dump) { border-top: 1px solid var(--line); padding-top: 0.5rem; }
.live :deep(button), input, select { color: var(--ink); background: var(--navy-750); border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 0.4rem 0.6rem; font: inherit; }
.live :deep(button) { cursor: pointer; }
.live :deep(button:disabled), input:disabled { cursor: not-allowed; opacity: 0.5; }
input { max-width: 18rem; }
</style>
