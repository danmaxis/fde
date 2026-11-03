<script setup lang="ts">
/**
 * People tab: a sortable, keyboard-navigable table with need bars, followed by
 * the detailed recorded daily-life panel. A status chip appears only when a
 * person's status differs from the quiet default, so the default text is not
 * repeated on every row. Sorting is presentation-only and never filters the
 * population.
 */
import { computed, ref } from 'vue'

import Bar from './Bar.vue'
import StateChip from './StateChip.vue'
import ActivityPanel from './ActivityPanel.vue'
import type { NeedBar } from '../model/personInspector'
import {
  DEFAULT_PERSON_SORT,
  PEOPLE_COLUMNS,
  nextPersonSort,
  readPeopleTable,
  type PeopleSort,
} from '../model/peopleTable'

const props = defineProps<{
  world: Record<string, unknown>
  events: readonly unknown[]
  quantityScale: number
  selectedPerson: number | null
}>()
const emit = defineEmits<{ 'select-person': [id: number | null] }>()

const sort = ref<PeopleSort>(DEFAULT_PERSON_SORT)
const table = computed(() => readPeopleTable(props.world, sort.value))
const needs = computed(() => table.value.rows[0]?.needs.map((need) => need.key) ?? [])

function toggleSort(key: string): void {
  sort.value = nextPersonSort(sort.value, key) ?? DEFAULT_PERSON_SORT
}

function ariaSort(key: string): 'ascending' | 'descending' | 'none' {
  if (sort.value.key !== key) return 'none'
  return sort.value.direction === 'asc' ? 'ascending' : 'descending'
}

function needFor(needsList: readonly NeedBar[], key: string): NeedBar | undefined {
  return needsList.find((need) => need.key === key)
}

/** Roving keyboard navigation across the table body. */
function onRowKeydown(event: KeyboardEvent, index: number): void {
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    const target = event.currentTarget as HTMLElement
    const rows = target.closest('tbody')?.querySelectorAll<HTMLElement>('tr[data-person]') ?? []
    const next = event.key === 'ArrowDown' ? rows[index + 1] : rows[index - 1]
    next?.focus()
  }
}
</script>

<template>
  <div class="people">
    <p class="people__hint">
      {{ table.total }} recorded people · sorted by
      {{ PEOPLE_COLUMNS.find((column) => column.key === sort.key)?.label ?? 'Person' }}
      {{ sort.direction === 'asc' ? 'ascending' : 'descending' }}. Sorting never filters the
      population. Arrow keys move between rows; a need with no recorded value sorts last.
    </p>
    <p v-for="note in table.notes" :key="note" class="unknown-note" role="status">{{ note }}</p>

    <div class="people__scroll">
      <table class="people__table" data-testid="people-table">
        <caption class="visually-hidden">
          Recorded people with their six needs, current activity and only non-default status
        </caption>
        <thead>
          <tr>
            <th v-for="column in PEOPLE_COLUMNS" :key="column.key" scope="col"
              :aria-sort="ariaSort(column.key)">
              <button type="button" class="people__sort" :data-column="column.key"
                @click="toggleSort(column.key)">
                {{ column.label }}
                <span aria-hidden="true" class="people__arrow">
                  {{ sort.key === column.key ? (sort.direction === 'asc' ? '▲' : '▼') : '↕' }}
                </span>
                <span v-if="column.hint" class="people__hint-inline">{{ column.hint }}</span>
              </button>
            </th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(row, index) in table.rows" :key="row.id" :data-person="row.id"
            :data-selected="row.id === selectedPerson" tabindex="0"
            :aria-current="row.id === selectedPerson ? 'true' : undefined"
            @click="emit('select-person', row.id)"
            @keydown.enter="emit('select-person', row.id)"
            @keydown="onRowKeydown($event, index)">
            <th scope="row" class="people__person">
              <span class="mono">#{{ row.id }}</span> {{ row.name }}
              <span v-if="row.membership !== null" class="people__meta">
                {{ row.membershipLabel ?? `organization ${row.membership}` }}
              </span>
              <span v-else class="people__meta">independent</span>
            </th>
            <td v-for="(need, needIndex) in row.needs" :key="need.key" class="people__need">
              <Bar :label="`${row.name} ${need.label}`" :value="need.value" :max="need.max"
                :text="need.value === null ? 'unknown' : `${need.value}`" compact />
              <span v-if="needIndex === 0" class="visually-hidden">{{ row.activity }}</span>
            </td>
            <td class="people__status">
              <span v-if="row.status.default" class="people__default" aria-label="Default status">
                <StateChip state="zero" text="" />
              </span>
              <span v-else class="people__chips">
                <StateChip v-for="label in row.status.nonDefault" :key="label" state="known" :text="label" />
                <span class="people__activity">{{ row.activity }}</span>
              </span>
            </td>
          </tr>
        </tbody>
      </table>
    </div>

    <p v-if="table.rows.length === 0" class="unknown-note" role="status">
      No readable population is recorded; this is unknown rather than an empty world.
    </p>

    <details class="people__text">
      <summary>Table alternative: recorded people as text</summary>
      <ul role="list">
        <li v-for="row in table.rows" :key="row.id">
          #{{ row.id }} {{ row.name }} — {{ row.activity }}.
          <template v-for="need in row.needs" :key="need.key">
            {{ need.label }} {{ need.value === null ? 'unknown' : `${need.value}/${need.max}` }}<template
              v-if="need.key !== needs.at(-1)">, </template>
          </template>
          <template v-if="!row.status.default"> · {{ row.status.nonDefault.join(', ') }}</template>
        </li>
      </ul>
    </details>

    <section class="people__detail" aria-labelledby="people-detail-heading">
      <h2 id="people-detail-heading">Per-person recorded activity, needs, receipts and decisions</h2>
      <ActivityPanel :world="world" :events="events" :quantity-scale="quantityScale" />
    </section>
  </div>
</template>
<style scoped>
.people { display: grid; gap: 0.6rem; min-width: 0; }
.people__hint { font-size: 0.78rem; color: var(--ink-muted); }
.unknown-note { font-size: 0.8rem; color: var(--state-unknown); border-left: 2px solid var(--state-unknown-line); padding-left: 0.5rem; }
.people__scroll { overflow-x: auto; border: 1px solid var(--line); border-radius: var(--radius); }
.people__table { width: 100%; border-collapse: collapse; font-size: 0.8rem; }
.people__table th, .people__table td { padding: 0.3rem 0.45rem; border-bottom: 1px solid var(--line-soft); text-align: left; vertical-align: middle; }
.people__table thead th { position: sticky; top: 0; background: var(--navy-850); font-size: 0.68rem; letter-spacing: 0.05em; text-transform: uppercase; }
.people__sort { display: inline-flex; align-items: baseline; gap: 0.25rem; background: none; border: 0;
  padding: 0.1rem 0.15rem; color: var(--ink-soft); font: inherit; font-size: 0.68rem;
  letter-spacing: 0.05em; text-transform: uppercase; cursor: pointer; }
.people__sort:hover { color: var(--ink); }
.people__arrow { font-size: 0.6rem; opacity: 0.7; }
.people__hint-inline { font-size: 0.6rem; color: var(--ink-muted); }
.people__table tbody tr { cursor: pointer; }
.people__table tbody tr:hover { background: var(--navy-800); }
.people__table tbody tr[data-selected='true'] { box-shadow: inset 3px 0 0 var(--teal-400); }
.people__table tbody tr:focus-visible { outline: none; box-shadow: var(--focus-ring); }
.people__person { display: flex; flex-wrap: wrap; gap: 0.3rem; align-items: baseline; font-weight: 500; }
.people__meta { font-size: 0.68rem; color: var(--ink-muted); }
.people__need { min-width: 5.5rem; }
.people__status { min-width: 6rem; }
.people__chips { display: inline-flex; flex-wrap: wrap; gap: 0.2rem; align-items: baseline; }
.people__activity { font-size: 0.68rem; color: var(--ink-muted); }
.people__default { opacity: 0.6; }
.people__text { font-size: 0.78rem; color: var(--ink-soft); }
.people__text ul { margin: 0.3rem 0 0; padding-left: 1.1rem; }
.people__detail { display: grid; gap: 0.6rem; border-top: 1px solid var(--line); padding-top: 0.7rem; min-width: 0; }
.people__detail > h2 { font-size: 0.8rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
</style>
