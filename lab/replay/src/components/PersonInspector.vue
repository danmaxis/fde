<script setup lang="ts">
/**
 * The inspector body: need bars plus the three separately labelled groups.
 * The view is already projected; this component only renders it, so no domain
 * fact can be introduced here.
 */
import Bar from './Bar.vue'
import StateChip from './StateChip.vue'
import type { PersonInspectorView } from '../model/personInspector'
import type { RawEvent } from '../model/eventTimeline'
import { cursorWindowNotice, personEventsAtCursor } from '../model/tickCursor'
import { computed } from 'vue'

const props = defineProps<{
  view: PersonInspectorView
  quantityScale: number
  cursorTick: number | null
  events?: readonly unknown[]
}>()

/** Presentation-only lookup in the snapshot's recorded window. */
const cursorEvents = computed(() => (props.view.kind === 'person'
  ? personEventsAtCursor(props.events ?? [], props.view.personId, props.cursorTick)
  : null))

function eventMessage(event: RawEvent): string {
  const message = event.raw.message
  return typeof message === 'string' && message.trim().length > 0 ? message : 'No message recorded.'
}
</script>

<template>
  <div v-if="view.kind === 'none'" class="inspector inspector--empty">
    <p>Select a person on the map, in the People table, or through the inspector selector to inspect their recorded state.</p>
  </div>
  <div v-else-if="view.kind === 'missing'" class="inspector inspector--empty" role="status">
    <p>Unknown: this snapshot records no person {{ view.personId }}. Nothing is invented for it.</p>
  </div>
  <div v-else class="inspector" role="region" aria-label="Person inspector">
    <header class="inspector__head">
      <h3>{{ view.name }}</h3>
      <p class="mono">#{{ view.personId }}
        <span v-if="view.organizationName"> · {{ view.organizationName }}</span>
        <span v-else-if="view.membership === null"> · independent (no membership recorded)</span>
        <span v-else> · organization {{ view.membership }}</span>
      </p>
      <p v-if="cursorTick === null" class="inspector__cursor">
        Tick not selected · values as recorded in this snapshot
      </p>
      <p v-else class="inspector__cursor">
        Need values are the current snapshot<template v-if="view.snapshotTick !== null"> (tick {{ view.snapshotTick }})</template>,
        not the values at tick {{ cursorTick }}: the snapshot carries no per-person history.
      </p>
    </header>

    <section v-if="cursorTick !== null && view.kind === 'person'" class="inspector__cursor-events"
      aria-labelledby="inspector-cursor-heading">
      <h4 id="inspector-cursor-heading">Recorded events at tick {{ cursorTick }}</h4>
      <template v-if="cursorEvents && !cursorEvents.windowKnown">
        <p class="unknown-note" role="status">
          The snapshot returned no readable event window, so this person's events at tick
          {{ cursorTick }} are unknown, not none.
        </p>
      </template>
      <template v-else-if="cursorEvents && cursorEvents.olderThanWindow">
        <p class="unknown-note" role="status">
          {{ cursorWindowNotice(cursorTick, cursorEvents.windowMin) }}. The snapshot returned no
          older records, so this is unknown, not an absence; the tick is outside the recorded
          event window, and no per-person state is reconstructed for it.
        </p>
      </template>
      <template v-else-if="cursorEvents && !cursorEvents.inWindow">
        <p class="unknown-note" role="status">
          Tick {{ cursorTick }} is outside the recorded event window (ticks
          {{ cursorEvents.windowMin }}–{{ cursorEvents.windowMax }}). No per-person state is
          reconstructed for it.
        </p>
      </template>
      <template v-else-if="cursorEvents && cursorEvents.events.length === 0">
        <p class="inspector__hint" role="status">
          No event involving this person is recorded at tick {{ cursorTick }} (recorded none).
        </p>
      </template>
      <ul v-else-if="cursorEvents" role="list" class="inspector__event-list">
        <li v-for="event in cursorEvents.events" :key="event.id">
          <span class="mono muted">tick {{ event.tick }} · #{{ event.id }}</span>
          <span>{{ event.kind }}</span>
          <span class="inspector__hint">{{ eventMessage(event) }}</span>
        </li>
      </ul>
    </section>

    <section class="inspector__needs" aria-labelledby="inspector-needs-heading">
      <h4 id="inspector-needs-heading">Needs (0–100)</h4>
      <ul role="list" class="need-list">
        <li v-for="need in view.needs" :key="need.key">
          <Bar :label="need.label" :value="need.value" :max="need.max"
            :text="need.value === null ? 'unknown' : `${need.value} / ${need.max}`" />
          <span v-if="need.stale && need.observedAt !== null" class="need__stale">
            observed tick {{ need.observedAt }} — stale
          </span>
          <span v-else-if="need.mapping" class="need__mapping">mapping {{ need.mapping }}</span>
        </li>
      </ul>
    </section>

    <section v-for="group in view.groups" :key="group.key" class="inspector__group"
      :data-group="group.key" :aria-labelledby="`inspector-${group.key}-heading`">
      <h4 :id="`inspector-${group.key}-heading`">{{ group.label }}</h4>
      <p class="inspector__hint">{{ group.hint }}</p>
      <dl class="rows">
        <div v-for="(row, index) in group.rows" :key="`${row.label}-${index}`">
          <dt>{{ row.label }}</dt>
          <dd>
            <span class="mono">{{ row.value }}</span>
            <StateChip v-if="row.state !== 'known'" :state="row.state" />
          </dd>
        </div>
      </dl>
    </section>
  </div>
</template>

<style scoped>
.inspector { display: grid; gap: 0.9rem; }
.inspector--empty { color: var(--ink-muted); font-size: 0.86rem; }
.inspector__head { display: grid; gap: 0.15rem; }
.inspector__head h3 { font-size: 0.98rem; }
.inspector__head .mono { font-size: 0.78rem; color: var(--ink-soft); }
.inspector__cursor { font-size: 0.72rem; color: var(--ink-muted); }
.inspector__needs, .inspector__group { display: grid; gap: 0.4rem; }
h4 { font-size: 0.72rem; letter-spacing: 0.1em; text-transform: uppercase; color: var(--teal-300); }
.inspector__hint { font-size: 0.72rem; color: var(--ink-muted); }
.inspector__cursor-events { display: grid; gap: 0.35rem; border-top: 1px solid var(--line-soft); padding-top: 0.5rem; }
.inspector__event-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.2rem; }
.inspector__event-list li { display: flex; flex-wrap: wrap; gap: 0.2rem 0.45rem; font-size: 0.76rem; }
.unknown-note { font-size: 0.78rem; color: var(--state-unknown); border-left: 2px solid var(--state-unknown-line); padding-left: 0.5rem; }
.need-list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem; }
.need-list li { display: grid; gap: 0.1rem; min-width: 0; }
.need__stale { font-size: 0.68rem; color: var(--state-stale); }
.need__mapping { font-size: 0.68rem; color: var(--ink-muted); }
.rows { margin: 0; display: grid; gap: 0.3rem; }
.rows > div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 0.2rem 0.6rem;
  border-bottom: 1px dotted var(--line-soft); padding-bottom: 0.2rem; }
.rows dt { font-size: 0.75rem; color: var(--ink-muted); }
.rows dd { margin: 0; display: inline-flex; flex-wrap: wrap; gap: 0.3rem; align-items: baseline;
  font-size: 0.78rem; min-width: 0; overflow-wrap: anywhere; }
</style>
