<script setup lang="ts">
import { calendarClock, clockText, type LabCalendar } from '../model/calendar'
/**
 * Events tab: a filtered timeline plus a "why" view. Filters cover tick range,
 * kind, organization, person and `rule_id`; clicking a row opens the recorded
 * `caused_by` chain backwards and the recorded consequences forwards. Nothing is
 * inferred from correlation, and a cause outside the returned window is listed
 * rather than dropped.
 *
 * The snapshot only returns a bounded window, so "Load older events" reads the
 * runtime's retained log through `GET /api/v1/events`, and a chain that leaves
 * the window is completed through `GET /api/v1/events/{id}/causes`. Both are
 * reads: a failure is shown as a failure, never as an empty history.
 */
import { computed, ref, watch } from 'vue'

import StateChip from './StateChip.vue'
import { filterAtCursor, hiddenUnknownText } from '../model/tickCursor'
import {
  CAUSAL_MAX_DEPTH,
  EMPTY_FILTERS,
  readEventFilters,
  readEventTimeline,
  walkCausalChain,
  type CausalNode,
  type EventFilters,
} from '../model/eventTimeline'
import {
  initialCausalExtra,
  initialOlderHistory,
  loadCausesFor,
  loadOlderEvents,
  mergeEvents,
  type CausesFetcher,
  type EventFetcher,
  type OlderHistoryState,
} from '../model/eventTimelineHistory'

const props = defineProps<{
  model: {
    events: readonly unknown[]
    people: readonly { readonly id: number, readonly label: string }[]
  }
  cursorTick: number | null
  /** "Only records at cursor": hide timeline rows recorded at another tick. */
  onlyAtCursor?: boolean
  /**
   * The returned-window boundary notice: the cursor predates the oldest event
   * the snapshot returned, so a filtered empty list is unknown, not none.
   */
  cursorNotice?: string | null
  /** Oldest event id the snapshot window carries: the "before" boundary. */
  historyBaseId?: number | null
  /** The snapshot's validated calendar, or null/absent when none is recorded. */
  calendar?: LabCalendar | null
  /** Server instance the loaded pages belong to; a reset clears them. */
  instanceId?: string | null
  /** Read-only pager for the retained log. Absent means paging is unavailable. */
  loadEvents?: EventFetcher
  /** Read-only causal neighbourhood for a chain that leaves the window. */
  loadCauses?: CausesFetcher
}>()

/** "Day D · HH:00" for a row's tick, or null when no calendar is recorded. */
function rowClock(tick: number | null | undefined): string | null {
  if (props.calendar === undefined || props.calendar === null) return null
  const clock = calendarClock(props.calendar, tick)
  return clock === null ? null : clockText(clock)
}
const emit = defineEmits<{
  'select-tick': [tick: number | null]
  'select-entities': [people: readonly number[]]
}>()

const filters = ref<EventFilters>(EMPTY_FILTERS)
const selectedId = ref<number | null>(null)
/** Older pages read from the retained log, oldest-first, deduplicated by id. */
const older = ref<OlderHistoryState>(initialOlderHistory())
const causalExtra = ref(initialCausalExtra())
/** Every recorded event this tab can see: the window plus pages it loaded. */
const pool = computed(() => mergeEvents(older.value.events, props.model.events, causalExtra.value.events))
const options = computed(() => readEventFilters(pool.value))
const timeline = computed(() => readEventTimeline(pool.value, filters.value))

/**
 * The cursor the timeline filters on, or null when the shared switch is off.
 * It runs on the rows the user's own filters produced, so the two filters
 * compose instead of one overwriting the other.
 */
const filterCursor = computed(() => (props.onlyAtCursor === true ? props.cursorTick : null))
const filterActive = computed(() => filterCursor.value !== null)
const cursorRows = computed(() =>
  filterAtCursor(timeline.value.rows, (row) => row.tick, filterCursor.value))
const chain = computed(() => (selectedId.value === null
  ? null
  : walkCausalChain(pool.value, selectedId.value)))

/** True while the tab holds records the snapshot window did not return. */
const loadedOlder = computed(() => older.value.events.length)
const canLoadOlder = computed(() => props.loadEvents !== undefined &&
  older.value.status !== 'loading' && !older.value.exhausted)

async function loadOlder(): Promise<void> {
  const fetcher = props.loadEvents
  if (fetcher === undefined || !canLoadOlder.value) return
  const boundary = props.historyBaseId ?? null
  older.value = { ...older.value, status: 'loading', error: null }
  older.value = await loadOlderEvents(fetcher, older.value, boundary)
}

/**
 * A chain that cites an id the tab does not hold is completed from the server's
 * recorded neighbourhood. The walk stays recorded-only: ids the server cannot
 * return remain listed as outside the window.
 */
watch(selectedId, async (id) => {
  causalExtra.value = initialCausalExtra()
  if (id === null || props.loadCauses === undefined) return
  const visible = walkCausalChain(pool.value, id)
  if (visible.focus === null || visible.missingCauses.length === 0) return
  causalExtra.value = { ...initialCausalExtra(), status: 'loading' }
  const loaded = await loadCausesFor(props.loadCauses, id)
  if (selectedId.value !== id) return
  causalExtra.value = loaded
})

/** A reset restarts event ids, so pages and the selected chain no longer apply. */
watch(() => props.instanceId, () => {
  older.value = initialOlderHistory()
  causalExtra.value = initialCausalExtra()
  selectedId.value = null
})

// `v-model` on <input type="number"> assigns a number, not a string: normalise
// before trimming, or typing a tick range throws and the filter never applies.
const tickMinText = ref<string | number>('')
const tickMaxText = ref<string | number>('')

function tickText(value: string | number): string {
  return typeof value === 'number' ? String(value) : value
}

function applyTickRange(): void {
  const min = tickText(tickMinText.value).trim() === '' ? null : Number(tickMinText.value)
  const max = tickText(tickMaxText.value).trim() === '' ? null : Number(tickMaxText.value)
  filters.value = {
    ...filters.value,
    tickMin: Number.isSafeInteger(min) ? min : null,
    tickMax: Number.isSafeInteger(max) ? max : null,
  }
}

function toggle<K extends 'kinds' | 'ruleIds'>(key: K, value: string): void {
  const current = filters.value[key] as readonly string[]
  const next = current.includes(value) ? current.filter((entry) => entry !== value) : [...current, value]
  filters.value = { ...filters.value, [key]: next }
}

function toggleNumber(key: 'people' | 'organizations', value: number): void {
  const current = filters.value[key]
  const next = current.includes(value) ? current.filter((entry) => entry !== value) : [...current, value]
  filters.value = { ...filters.value, [key]: next }
}

function reset(): void {
  filters.value = EMPTY_FILTERS
  tickMinText.value = ''
  tickMaxText.value = ''
}

function select(rowId: number, tick: number | null): void {
  selectedId.value = rowId
  emit('select-tick', tick)
  emit('select-entities', [])
}

function selectChainEntities(): void {
  if (chain.value === null) return
  emit('select-entities', chain.value.entities.people)
}

function flatten(nodes: readonly CausalNode[], depth = 0): { node: CausalNode, depth: number }[] {
  return nodes.flatMap((node) => [{ node, depth }, ...flatten(node.causes, depth + 1)])
}

const causeRows = computed(() => (chain.value === null ? [] : flatten(chain.value.causes)))
const consequenceRows = computed(() => (chain.value === null ? [] : flatten(chain.value.consequences)))
const activeCount = computed(() => filters.value.kinds.length + filters.value.ruleIds.length +
  filters.value.people.length + filters.value.organizations.length +
  (filters.value.tickMin === null ? 0 : 1) + (filters.value.tickMax === null ? 0 : 1))
</script>

<template>
  <div class="events">
    <p class="events__hint">
      {{ timeline.matching }} of {{ timeline.total }} loaded events match. This is the recorded
      window plus any older pages loaded, not complete history; an empty result is a recorded
      none, not a claim that nothing happened.
    </p>
    <section class="older" aria-labelledby="older-heading">
      <h2 id="older-heading">Older history</h2>
      <div class="older__row">
        <button type="button" data-history="older" :disabled="!canLoadOlder" @click="loadOlder">
          {{ older.status === 'loading' ? 'Loading older events…' : 'Load older events' }}
        </button>
        <p class="older__note">
          <template v-if="loadedOlder > 0">
            {{ loadedOlder }} older record{{ loadedOlder === 1 ? '' : 's' }} loaded.
          </template>
          <template v-if="older.total !== null">
            {{ older.total }} retained record{{ older.total === 1 ? '' : 's' }} precede the window.
          </template>
          <template v-if="older.exhausted">
            The runtime retains no older record; the beginning of its history is reached.
          </template>
          <template v-if="!loadEvents">
            History paging is unavailable in this view.
          </template>
        </p>
      </div>
      <p v-if="older.error" class="unknown-note" role="status">
        The older history could not be read ({{ older.error }}). The window above is unchanged;
        this is a known failure, not an empty past.
      </p>
    </section>
    <p v-if="filterActive" class="filter-note" role="status">
      <template v-if="cursorNotice">
        {{ cursorNotice }}. This filter can only show records the returned window still carries.
        {{ hiddenUnknownText(cursorRows.hiddenUnknown) }}.
      </template>
      <template v-else>
        Showing events recorded at tick {{ cursorTick }}.
        {{ hiddenUnknownText(cursorRows.hiddenUnknown) }}.
      </template>
    </p>

    <section class="filters" aria-labelledby="event-filters-heading">
      <h2 id="event-filters-heading">Filters</h2>
      <div class="filters__row">
        <label>Tick from
          <input v-model="tickMinText" type="number" min="0" step="1"
            :placeholder="options.tickMin === null ? 'unknown' : String(options.tickMin)" @change="applyTickRange">
        </label>
        <label>Tick to
          <input v-model="tickMaxText" type="number" min="0" step="1"
            :placeholder="options.tickMax === null ? 'unknown' : String(options.tickMax)" @change="applyTickRange">
        </label>
        <button type="button" :disabled="activeCount === 0" @click="reset">Clear filters</button>
      </div>
      <fieldset>
        <legend>Type</legend>
        <label v-for="kind in options.kinds" :key="kind" class="option">
          <input type="checkbox" :checked="filters.kinds.includes(kind)" @change="toggle('kinds', kind)">
          <span class="mono">{{ kind }}</span>
        </label>
      </fieldset>
      <fieldset>
        <legend>Rule</legend>
        <label v-for="rule in options.ruleIds" :key="rule" class="option">
          <input type="checkbox" :checked="filters.ruleIds.includes(rule)" @change="toggle('ruleIds', rule)">
          <span class="mono">{{ rule }}</span>
        </label>
      </fieldset>
      <fieldset>
        <legend>Person</legend>
        <p v-if="options.people.length === 0" class="filters__none">No event in the window records an actor.</p>
        <label v-for="person in options.people" :key="person" class="option">
          <input type="checkbox" :checked="filters.people.includes(person)" @change="toggleNumber('people', person)">
          <span class="mono">#{{ person }}</span>
        </label>
      </fieldset>
      <fieldset>
        <legend>Organization</legend>
        <p v-if="options.organizations.length === 0" class="filters__none">
          No event in the window records an organization.
        </p>
        <label v-for="organization in options.organizations" :key="organization" class="option">
          <input type="checkbox" :checked="filters.organizations.includes(organization)"
            @change="toggleNumber('organizations', organization)">
          <span class="mono">org {{ organization }}</span>
        </label>
      </fieldset>
    </section>

    <p v-if="!timeline.known" class="unknown-note" role="status">
      The snapshot returned no readable event list; the timeline is unknown rather than empty.
    </p>
    <p v-else-if="timeline.rows.length === 0" class="unknown-note" role="status">
      No event in the returned window matches these filters (recorded none).
    </p>
    <p v-else-if="filterActive && cursorRows.rows.length === 0" class="unknown-note" role="status">
      <template v-if="cursorNotice">
        {{ cursorNotice }}. No older record was returned, so an empty list at this tick is
        unknown, not none.
      </template>
      <template v-else>
        No event is recorded at tick {{ cursorTick }}; the filter hides the other ticks.
        {{ timeline.rows.length }} returned event(s) match the filters in total.
      </template>
    </p>

    <div class="events__body">
      <ol class="timeline" aria-label="Event timeline">
        <li v-for="row in cursorRows.rows" :key="row.id" :data-event="row.id"
          :data-selected="row.id === selectedId" :data-cursor="row.tick === cursorTick">
          <button type="button" class="timeline__row" @click="select(row.id, row.tick)">
            <span class="timeline__tick mono">t{{ row.tick ?? '?' }}<template v-if="rowClock(row.tick)"> · {{ rowClock(row.tick) }}</template></span>
            <span class="timeline__kind">{{ row.kind }}</span>
            <span class="timeline__summary">{{ row.summary }}</span>
            <span class="timeline__meta mono">
              #{{ row.id }}
              <template v-if="row.actor !== null"> · person {{ row.actor }}</template>
              <template v-if="row.organization !== null"> · org {{ row.organization }}</template>
              <template v-if="row.ruleId !== null"> · {{ row.ruleId }}</template>
              <template v-if="row.causedBy.length > 0"> · after {{ row.causedBy.join(', ') }}</template>
            </span>
          </button>
        </li>
      </ol>

      <aside class="why" aria-labelledby="why-heading">
        <h2 id="why-heading">Why</h2>
        <template v-if="chain === null">
          <p class="why__empty">Select an event to walk its recorded causes and consequences.</p>
        </template>
        <template v-else-if="chain.focus === null">
          <p class="unknown-note" role="status">{{ chain.notes[0] }}</p>
        </template>
        <template v-else>
          <section class="why__focus" aria-labelledby="why-focus-heading">
            <h3 id="why-focus-heading">What happened</h3>
            <p><span class="mono">t{{ chain.focus.tick ?? '?' }} · #{{ chain.focus.id }}</span>
              {{ chain.focus.kind }}</p>
            <p v-if="chain.focus.ruleId" class="why__rule mono">rule {{ chain.focus.ruleId }}</p>
          </section>

          <section class="why__causes" aria-labelledby="why-causes-heading">
            <h3 id="why-causes-heading">Where it came from (recorded causes)</h3>
            <p v-if="chain.missingCauses.length > 0" class="unknown-note" role="status">
              Outside the returned window:
              <span class="mono">{{ chain.missingCauses.map((id) => `#${id}`).join(', ') }}</span>.
              Listed, not reconstructed.
            </p>
            <ul v-if="causeRows.length > 0" role="tree" aria-label="Recorded causes">
              <li v-for="entry in causeRows" :key="`${entry.node.event.id}-${entry.depth}`" role="treeitem"
                :aria-level="entry.depth + 1" class="why__node" :data-cyclic="entry.node.cyclic"
                :style="{ marginLeft: `${entry.depth}rem` }">
                <span class="mono">↳ t{{ entry.node.event.tick ?? '?' }} #{{ entry.node.event.id }}</span>
                {{ entry.node.event.kind }}
                <StateChip v-if="entry.node.cyclic" state="unsupported" text="cycle" />
              </li>
            </ul>
            <p v-else class="why__empty">
              No recorded cause inside the window. That is not a claim that this event was uncaused.
            </p>
          </section>

          <section class="why__consequences" aria-labelledby="why-consequences-heading">
            <h3 id="why-consequences-heading">What it triggered (recorded consequences)</h3>
            <ul v-if="consequenceRows.length > 0" role="tree" aria-label="Recorded consequences">
              <li v-for="entry in consequenceRows" :key="`${entry.node.event.id}-${entry.depth}`" role="treeitem"
                :aria-level="entry.depth + 1" class="why__node"
                :style="{ marginLeft: `${entry.depth}rem` }">
                <span class="mono">↳ t{{ entry.node.event.tick ?? '?' }} #{{ entry.node.event.id }}</span>
                {{ entry.node.event.kind }}
              </li>
            </ul>
            <p v-else class="why__empty">No later event in the window cites this one.</p>
          </section>

          <p v-if="causalExtra.status === 'loading'" class="why__note" role="status">
            Reading the recorded chain outside the window…
          </p>
          <p v-else-if="causalExtra.status === 'failed'" class="unknown-note" role="status">
            The recorded chain outside the window could not be read ({{ causalExtra.error }}).
            Anything still listed as outside the window is unknown, not uncaused.
          </p>
          <p v-else-if="causalExtra.events.length > 0" class="why__note">
            {{ causalExtra.events.length }} recorded neighbour{{ causalExtra.events.length === 1 ? '' : 's' }}
            of this event were read from the retained history.
          </p>
          <p v-for="note in chain.notes" :key="note" class="why__note">{{ note }}</p>
          <button type="button" class="why__select" @click="selectChainEntities">
            Select the entities this event involves
          </button>
        </template>
      </aside>
    </div>
  </div>
</template>

<style scoped>
.events { display: grid; gap: 0.7rem; min-width: 0; }
.events__hint { font-size: 0.78rem; color: var(--ink-muted); }
.older { display: grid; gap: 0.35rem; }
.older__row { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; }
.older__note { font-size: 0.74rem; color: var(--ink-muted); }
/* The "Only records at cursor" state is visible text, not a silent filter. */
.filter-note { font-size: 0.76rem; color: var(--ink-soft); border-left: 2px solid var(--teal-400);
  padding-left: 0.5rem; }
.unknown-note { font-size: 0.8rem; color: var(--state-unknown); border-left: 2px solid var(--state-unknown-line); padding-left: 0.5rem; }
.filters { display: grid; gap: 0.5rem; padding: 0.6rem; border: 1px solid var(--line); border-radius: var(--radius); }
h2 { font-size: 0.8rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
.filters__row { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: end; }
.filters fieldset { display: flex; flex-wrap: wrap; gap: 0.2rem 0.8rem; border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm); padding: 0.35rem 0.5rem; min-width: 0; }
.filters legend { font-size: 0.7rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-muted); padding-inline: 0.25rem; }
.option { display: inline-flex; gap: 0.25rem; align-items: center; font-size: 0.76rem; }
.filters__none { font-size: 0.74rem; color: var(--ink-muted); }
.events__body { display: grid; gap: 0.9rem; grid-template-columns: minmax(0, 1fr); }
@media (min-width: 1000px) {
  .events__body { grid-template-columns: minmax(0, 1.35fr) minmax(19rem, 1fr); align-items: start; }
}
.timeline { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.2rem; max-height: 34rem; overflow: auto;
  border: 1px solid var(--line); border-radius: var(--radius); }
.timeline li { border-bottom: 1px solid var(--line-soft); }
.timeline li[data-selected='true'] { background: var(--navy-800); box-shadow: inset 3px 0 0 var(--teal-400); }
.timeline li[data-cursor='true'] { box-shadow: inset 3px 0 0 var(--state-stale); }
.timeline__row { display: grid; grid-template-columns: auto auto minmax(0, 1fr); gap: 0.1rem 0.5rem; width: 100%;
  text-align: left; background: none; border: 0; padding: 0.35rem 0.5rem; color: var(--ink);
  font: inherit; font-size: 0.78rem; cursor: pointer; }
.timeline__row:hover { background: var(--navy-800); }
.timeline__tick { color: var(--teal-300); }
.timeline__kind { font-weight: 600; }
.timeline__summary { color: var(--ink-soft); grid-column: 3; }
.timeline__meta { grid-column: 1 / -1; font-size: 0.68rem; color: var(--ink-muted); }
.why { display: grid; gap: 0.6rem; min-width: 0; }
.why__focus, .why__causes, .why__consequences { display: grid; gap: 0.3rem; }
h3 { font-size: 0.76rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-soft); }
.why__rule { font-size: 0.74rem; color: var(--ink-muted); }
.why__node { list-style: none; font-size: 0.78rem; padding: 0.1rem 0; }
.why__node .mono { color: var(--teal-300); margin-right: 0.3rem; }
.why__empty, .why__note { font-size: 0.76rem; color: var(--ink-muted); }
.why__select { justify-self: start; font-size: 0.78rem; }
ol, ul { margin: 0; padding: 0; }
button, input { font: inherit; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line);
  border-radius: var(--radius-sm); padding: 0.28rem 0.5rem; }
button { cursor: pointer; }
button:disabled { cursor: not-allowed; opacity: 0.5; }
input[type='checkbox'] { accent-color: var(--teal-400); }
</style>
