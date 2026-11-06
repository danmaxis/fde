<script setup lang="ts">
import { computed } from 'vue'

import { metricText, type BrowserProfile, type ProfileSnapshot } from '../model/live'
import { dumpBytes } from '../model/rawDump'
import RawDump from './RawDump.vue'

const props = defineProps<{
  profile: ProfileSnapshot
  transportProfile?: ProfileSnapshot
  browser: BrowserProfile
  revision: number
  disabled: boolean
}>()
defineEmits<{
  toggle: [enabled: boolean]
  reset: []
  export: []
}>()

const local = computed(() => {
  void props.revision
  return ['fetch', 'decode', 'render'].map((phase) => {
    const samples = props.browser.samples.filter((sample) => sample.phase === phase)
    return { phase, calls: samples.length,
      mean: samples.length ? samples.reduce((total, sample) => total + sample.milliseconds, 0) / samples.length : null }
  })
})
const engineDump = computed(() => JSON.stringify(
  { diagnostics: props.profile.diagnostics, samples: props.profile.samples }, null, 2,
))
const engineBytes = computed(() => dumpBytes(engineDump.value))
const transportDump = computed(() => JSON.stringify(
  { diagnostics: props.transportProfile?.diagnostics, samples: props.transportProfile?.samples }, null, 2,
))
const transportBytes = computed(() => dumpBytes(transportDump.value))
const ms = (ns: number) => (ns / 1_000_000).toFixed(6)
</script>

<template>
  <section class="profiler" aria-labelledby="profiler-title">
    <h2 id="profiler-title">Optional profiler · noncanonical diagnostics</h2>
    <p>{{ profile.enabled ? 'Collection enabled' : 'Collection disabled — retained readings are stale, not refreshed' }}</p>
    <div class="actions">
      <button :disabled="disabled" @click="$emit('toggle', !profile.enabled)">
        {{ profile.enabled ? 'Disable collection' : 'Enable collection' }}
      </button>
      <button :disabled="disabled" @click="$emit('reset')">Reset engine + server + local buffers</button>
      <button @click="$emit('export')">Download diagnostics JSON</button>
    </div>
    <p>Toggle/reset controls apply to engine and server snapshot/encoding collection. Browser collection follows the accepted engine toggle.</p>
    <p>Inclusive wall time, not CPU time. Do not sum engine, server or browser timings as exclusive costs; nested totals may overlap.</p>
    <h3>Engine phases</h3>
    <p>Window: {{ profile.retained }}/{{ profile.capacity }} retained samples across all phases · dropped {{ profile.dropped }} since reset.</p>
    <div class="scroll">
      <table>
        <caption>Engine phases · retained-window statistics · durations in milliseconds</caption>
        <thead><tr><th>Phase</th><th>Calls</th><th>Work items</th><th>Total ms</th><th>Mean ms</th><th>p50 ms</th><th>p95 ms</th><th>Max ms</th></tr></thead>
        <tbody>
          <tr v-for="(stats, name) in profile.phases" :key="name">
            <th scope="row">{{ name }}{{ stats.totals_saturated ? ' (totals saturated)' : '' }}</th>
            <td>{{ stats.calls }}</td><td>{{ stats.work_items }}</td>
            <td>{{ ms(stats.total_elapsed_ns) }}</td><td>{{ ms(stats.mean_ns) }}</td>
            <td>{{ ms(stats.p50_ns) }}</td><td>{{ ms(stats.p95_ns) }}</td><td>{{ ms(stats.max_ns) }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <p v-if="!profile.retained">No engine samples recorded in this window.</p>
    <h3>Whole-process latest reading (not per-phase allocation)</h3>
    <p>CPU cumulative: {{ metricText(profile.process?.cpu_ticks, 'OS ticks') }}. No percent or seconds conversion.</p>
    <p>Resident memory: {{ metricText(profile.process?.rss_bytes, 'bytes') }}.</p>
    <p v-if="!profile.process_metrics">Process collection is not configured; any retained reading is not refreshed.</p>
    <RawDump name="Engine diagnostics and retained tick history"
      :records="profile.samples.length" :bytes="engineBytes" :text="engineDump" unit="sample">
      <pre>{{ engineDump }}</pre>
    </RawDump>
    <h3>Server snapshot / JSON encoding · separate transport diagnostics</h3>
    <p>Snapshot creation and JSON encoding only, not network delivery or browser fetch time. Durations are inclusive wall nanoseconds converted to milliseconds; work counts are serialized bytes.</p>
    <p>One-response-delayed, prior-completed window: this response's own encoding is not included until a later response.</p>
    <template v-if="transportProfile">
      <p>{{ transportProfile.enabled ? 'Server transport collection enabled' : 'Server transport collection disabled — retained readings are stale, not refreshed' }}</p>
      <p>Window: {{ transportProfile.retained }}/{{ transportProfile.capacity }} retained samples across transport phases · dropped {{ transportProfile.dropped }} since reset.</p>
      <div class="scroll">
        <table>
          <caption>Server snapshot / JSON encoding · retained-window statistics · durations in milliseconds</caption>
          <thead><tr><th>Phase</th><th>Calls</th><th>Serialized bytes</th><th>Total ms</th><th>Mean ms</th><th>p50 ms</th><th>p95 ms</th><th>Max ms</th></tr></thead>
          <tbody>
            <tr v-for="(stats, name) in transportProfile.phases" :key="name">
              <th scope="row">{{ name }}{{ stats.totals_saturated ? ' (totals saturated)' : '' }}</th>
              <td>{{ stats.calls }}</td><td>{{ stats.work_items }}</td>
              <td>{{ ms(stats.total_elapsed_ns) }}</td><td>{{ ms(stats.mean_ns) }}</td>
              <td>{{ ms(stats.p50_ns) }}</td><td>{{ ms(stats.p95_ns) }}</td><td>{{ ms(stats.max_ns) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
      <p v-if="!transportProfile.retained">No completed server transport samples recorded in this window.</p>
      <RawDump name="Server transport diagnostics and retained samples"
        :records="transportProfile.samples.length" :bytes="transportBytes" :text="transportDump"
        unit="sample">
        <p>Work items are serialized bytes.</p>
        <pre>{{ transportDump }}</pre>
      </RawDump>
    </template>
    <p v-else>Unavailable — this server snapshot does not provide transport_profiler. Server snapshot/encoding cost is unknown, not zero.</p>
    <h3>Browser-only local window · {{ browser.enabled ? 'enabled' : 'disabled; retained readings stale' }}</h3>
    <p>At most 256 samples across fetch/decode/render. Dropped {{ browser.dropped }} since reset.</p>
    <p>Fetch ends at response headers; decode includes body reading, JSON and validation. Render measures Vue nextTick DOM commit, not GPU frames or FPS.</p>
    <div class="scroll">
      <table>
        <caption>Browser diagnostics, separate from engine phases</caption>
        <thead><tr><th>Phase</th><th>Calls</th><th>Mean ms</th></tr></thead>
        <tbody><tr v-for="row in local" :key="row.phase"><th scope="row">{{ row.phase }}</th>
          <td>{{ row.calls }}</td><td>{{ row.mean === null ? 'Not sampled' : row.mean.toFixed(3) }}</td></tr></tbody>
      </table>
    </div>
    <p>Reset clears engine, server transport and local windows only after the server accepts the reset. Collection settings are retained; the server transport window is reported with the response delay described above.</p>
  </section>
</template>

<style scoped>
.profiler { display: grid; gap: 0.75rem; min-width: 0; }
/* A grid item defaults to min-width:auto, so a wide table would otherwise
   stretch the whole panel instead of scrolling inside its own box. */
.profiler > * { min-width: 0; }
.actions { display: flex; flex-wrap: wrap; gap: 0.5rem; }
.scroll { overflow-x: auto; min-width: 0; }
table { width: 100%; border-collapse: collapse; font-size: 0.85rem; }
caption { text-align: left; color: var(--ink-muted); }
th, td { text-align: left; padding: 0.4rem; border-bottom: 1px solid var(--line); }
pre { max-height: 25rem; overflow: auto; font-size: 0.8rem; }
</style>
