<script setup lang="ts">
/**
 * Needs × activity heatmap. The cell value is the runtime-advertised tuning rate,
 * with the population actually recorded in that activity beside each row. A cell
 * with no recorded parameter is shown as unknown — never as a zero rate — and the
 * table underneath is the text alternative to the colour grid.
 */
import type { Heatmap } from '../model/correlation'

defineProps<{ heatmap: Heatmap }>()

function intensity(rate: number, max: number): number {
  if (max <= 0) return 0
  return Math.max(0, Math.min(100, Math.round((rate / max) * 100)))
}
</script>

<template>
  <section class="heatmap" aria-labelledby="heatmap-heading" data-testid="need-activity-heatmap">
    <h3 id="heatmap-heading">Needs × activity (recorded tuning rate)</h3>
    <p class="heatmap__hint">
      Each cell is the rate the runtime advertises for that activity and need, in need points
      per tick. Positive values drain the need; the recorded sign is shown as text, never by
      colour alone.
    </p>
    <p v-if="!heatmap.known" class="heatmap__unknown" role="status">
      No tuning metadata is available, so this heatmap is unknown rather than empty.
    </p>
    <template v-else>
      <table class="heatmap__table">
        <caption class="visually-hidden">
          Recorded tuning rate per activity and need, with the recorded population in each activity
        </caption>
        <thead>
          <tr>
            <th scope="col">Activity</th>
            <th v-for="need in heatmap.needs" :key="need" scope="col">{{ need }}</th>
            <th scope="col">Population</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in heatmap.rows" :key="row.activity" :data-activity="row.activity">
            <th scope="row">{{ row.activity }}</th>
            <td v-for="cell in row.cells" :key="cell.need"
              :data-rate="cell.rate === null ? 'unknown' : cell.rate"
              :data-changed="cell.changed"
              :style="cell.rate === null ? undefined : { background: `color-mix(in srgb, var(--series-3) ${intensity(cell.rate, heatmap.maxRate)}%, transparent)` }">
              <span class="mono">{{ cell.rate === null ? 'unknown' : cell.rate }}</span>
            </td>
            <td class="mono">{{ row.population }}</td>
          </tr>
        </tbody>
      </table>
      <ul class="heatmap__notes" role="list">
        <li v-for="note in heatmap.notes" :key="note">{{ note }}</li>
      </ul>
    </template>
  </section>
</template>

<style scoped>
.heatmap { display: grid; gap: 0.45rem; min-width: 0; }
h3 { font-size: 0.76rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-soft); }
.heatmap__hint { font-size: 0.74rem; color: var(--ink-muted); }
.heatmap__unknown { font-size: 0.78rem; color: var(--state-unknown); }
.heatmap__table { width: 100%; border-collapse: collapse; font-size: 0.76rem; }
.heatmap__table th, .heatmap__table td {
  border: 1px solid var(--line-soft);
  padding: 0.2rem 0.35rem;
  text-align: center;
}
.heatmap__table thead th { font-size: 0.66rem; letter-spacing: 0.05em; text-transform: uppercase; color: var(--ink-muted); }
.heatmap__table tbody th { text-align: left; color: var(--ink-soft); font-weight: 600; }
.heatmap__table td[data-changed='true'] { outline: 1px solid var(--state-unknown-line); }
.heatmap__notes { margin: 0; padding-left: 1.1rem; font-size: 0.72rem; color: var(--ink-muted); }
</style>
