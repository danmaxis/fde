<script setup lang="ts">
/**
 * The inspector body: need bars plus the three separately labelled groups.
 * The view is already projected; this component only renders it, so no domain
 * fact can be introduced here.
 */
import Bar from './Bar.vue'
import StateChip from './StateChip.vue'
import type { PersonInspectorView } from '../model/personInspector'

defineProps<{
  view: PersonInspectorView
  quantityScale: number
  cursorTick: number | null
}>()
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
      <p class="inspector__cursor">
        Tick {{ cursorTick === null ? 'not selected' : cursorTick }} · values as recorded in this snapshot
      </p>
    </header>

    <section class="inspector__needs" aria-labelledby="inspector-needs-heading">
      <h4 id="inspector-needs-heading">Needs (0–100)</h4>
      <ul role="list" class="need-list">
        <li v-for="need in view.needs" :key="need.key">
          <Bar :label="need.label" :value="need.value" :max="need.max"
            :text="need.value === null ? 'unknown' : `${need.value} / ${need.max}`" compact />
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
