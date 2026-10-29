<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watch } from 'vue'

import { boundedInteger, isRecord } from '../model/live'
import { LiveClient, type Action, type StreamLike } from '../model/liveClient'
import ProfilerPanel from './ProfilerPanel.vue'
import { pageCollection } from '../model/pagination'
import LabTileMap from './LabTileMap.vue'
import { parseTileWorld } from '../model/tileWorld'
import ActivityPanel from './ActivityPanel.vue'
import ScheduledWorkPanel from './ScheduledWorkPanel.vue'
import InstitutionsPanel from './InstitutionsPanel.vue'
import EconomyPanel from './EconomyPanel.vue'
import HostControls from './HostControls.vue'
import TuningPanel from './TuningPanel.vue'
import { LAB_KINDS, isLabKind, resolveHostCommands, type HostPayload } from '../model/hostCommands'
import { CANONICAL_QUANTITY_SCALE } from '../model/quantity'
import { personDisplayName } from '../model/personNames'
import { focusSectionForEvent } from '../model/institutions'
import type { ScheduledWorkEventView } from '../model/projections'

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
const resetKind = ref('')
const hostError = ref<string | null>(null)
const tuningError = ref<string | null>(null)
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

async function act(action: Action, fields: Record<string, unknown> = {}): Promise<void> {
  localError.value = null
  hostError.value = null
  confirmReset.value = false
  try { await client.act(action, fields) }
  catch (error) { localError.value = error instanceof Error ? error.message : String(error) }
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

onMounted(() => client.start())
onUnmounted(() => {
  mounted = false
  client.dispose()
})
</script>

<template>
  <a class="skip-link" href="#live-main">Skip to live simulation</a>
  <div class="shell live">
    <header>
      <nav aria-label="Viewer mode"><strong class="badge">LIVE SIMULATION</strong> · <a href="?mode=replay">Read-only scripted replay</a></nav>
      <h1>{{ view.snapshot?.scenario.title ?? 'FDE Live Simulation Lab' }}</h1>
      <p>Rust owns simulation state. This browser inspects snapshots and submits explicit runtime controls; it never runs domain decisions.</p>
      <p role="status">{{ view.connected ? (view.streamConnected ? 'Connected · SSE + snapshot polling' : 'Connected by snapshot · SSE unavailable/reconnecting; polling fallback') : 'Disconnected / awaiting a valid snapshot' }}
        {{ view.loading ? ' · fetching snapshot' : '' }}{{ view.pending ? ' · control request pending' : '' }}</p>
    </header>
    <div v-if="view.error || localError" class="error" role="alert">
      <p>{{ view.error ?? localError }}</p><p>Controls disabled on connection/protocol error. Mutations are never retried automatically.</p>
    </div>
    <button :disabled="view.loading || view.pending" @click="resnapshot">Reconnect / fetch authoritative snapshot</button>
    <p v-if="view.notice" role="status">{{ view.notice }}</p>
    <template v-if="view.snapshot">
      <section aria-label="Live runtime controls">
        <p><strong>{{ view.snapshot.running ? 'Running' : 'Paused' }}</strong> · tick {{ view.snapshot.tick }} · version {{ view.snapshot.state_version }} · seed {{ view.snapshot.seed }} · {{ view.snapshot.speed_ticks_per_second }} ticks/s</p>
        <p class="identity">Instance {{ view.snapshot.instance_id }} · state hash {{ view.snapshot.state_hash }}</p>
        <p v-if="!view.connected || view.error">Retained snapshot — stale until resynchronized.</p>
        <div class="controls">
          <button :disabled="!view.canControl || view.snapshot.running" @click="act('start')">Start</button>
          <button :disabled="!view.canControl || !view.snapshot.running" @click="act('pause')">Pause</button>
          <button :disabled="!view.canControl || view.snapshot.running" @click="act('step', { ticks: 1 })">+1 tick</button>
          <label>Ticks (1–100) <input v-model="ticks" type="number" min="1" max="100" step="1" :disabled="!view.canControl"></label>
          <button :disabled="!view.canControl || view.snapshot.running || !ticksValid" @click="act('step', { ticks: integerInput(ticks) })">+N ticks</button>
          <label>Speed (ticks/s, 1–20) <input v-model="speed" type="number" min="1" max="20" step="1" :disabled="!view.canControl"></label>
          <button :disabled="!view.canControl || !speedValid" @click="act('speed', { ticks_per_second: integerInput(speed) })">Set speed</button>
          <label>Reset seed (0–4294967295) <input v-model="seed" type="number" min="0" max="4294967295" step="1" :disabled="!view.canControl"></label>
          <label>Reset population <input v-model="population" type="number" min="1" step="1" :disabled="!view.canControl"></label>
          <label>Reset laboratory kind
            <select v-model="resetKind" :disabled="!view.canControl">
              <option value="">Keep current</option>
              <option v-for="kind in LAB_KINDS" :key="kind" :value="kind">{{ kind }}</option>
            </select>
          </label>
          <button :disabled="!view.canControl || !seedValid || !populationValid" @click="confirmReset = true">Reset…</button>
        </div>
        <div v-if="confirmReset" class="confirmation" role="group" aria-label="Confirm destructive reset">
          <p>Discard the current runtime and restart the laboratory{{ resetKind ? ` as ${resetKind}` : '' }} with seed {{ seed }} and {{ population }} people? This is not a replay seek.</p>
          <button :disabled="!view.canControl || !seedValid || !populationValid" @click="act('reset', { seed: integerInput(seed), population: integerInput(population), ...(isLabKind(resetKind) ? { kind: resetKind } : {}) })">Confirm reset</button>
          <button @click="confirmReset = false">Cancel</button>
        </div>
      </section>
      <main id="live-main">
        <LabTileMap v-if="tileMap.map" :key="view.snapshot.instance_id" :map="tileMap.map" :world="view.snapshot.world" />
        <p v-else-if="tileMap.error" role="alert">Laboratory map unavailable: {{ tileMap.error }}</p>
        <HostControls
          :can-control="view.canControl"
          :tick="view.snapshot.tick"
          :quantity-scale="CANONICAL_QUANTITY_SCALE"
          :people="hostPeople"
          :commands="hostCommands"
          :error="hostError"
          @submit="submitHost"
        />
        <TuningPanel
          :can-control="view.canControl"
          :tuning="view.snapshot.tuning"
          :commands="hostCommands"
          :error="tuningError"
          @submit="submitTuning"
        />
        <ActivityPanel
          :world="view.snapshot.world"
          :events="view.snapshot.events"
          :quantity-scale="CANONICAL_QUANTITY_SCALE"
        />
        <ScheduledWorkPanel
          :world="view.snapshot.world"
          :events="view.snapshot.events"
          :quantity-scale="CANONICAL_QUANTITY_SCALE"
          @select-event="focusScheduledEvent"
        />
        <InstitutionsPanel
          :world="view.snapshot.world"
          :events="view.snapshot.events"
          @select-event="focusScheduledEvent"
        />
        <EconomyPanel
          :world="view.snapshot.world"
          :events="view.snapshot.events"
          :quantity-scale="CANONICAL_QUANTITY_SCALE"
          @select-event="focusScheduledEvent"
        />
        <section aria-labelledby="world-title">
          <h2 id="world-title">Authoritative World · read-only state inspector</h2>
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
          <pre v-else>{{ JSON.stringify(inspected, null, 2) }}</pre>
        </section>
        <section aria-labelledby="events-title">
          <h2 id="events-title">Recorded events / causal evidence</h2>
          <p>Only server-provided records. Inputs, effects, causes and rules are shown exactly when present; no retrospective explanation is fabricated.</p>
          <label>Filter recorded JSON (person, tick, rule or cause ID) <input v-model="eventFilter" type="search"></label>
          <p>{{ events.length }} matching / {{ view.snapshot.events.length }} returned events. This view does not claim the server window is complete history.</p>
          <details v-for="(event, index) in events" :key="index"><summary>Recorded event {{ index + 1 }}</summary><pre>{{ JSON.stringify(event, null, 2) }}</pre></details>
        </section>
        <ProfilerPanel :profile="view.snapshot.profiler" :browser="client.browser" :revision="revision"
          :transport-profile="view.snapshot.transport_profiler"
          :disabled="!view.canControl" @toggle="act('profiler', { enabled: $event })"
          @reset="act('profiler/reset')" @export="exportDiagnostics" />
      </main>
    </template>
    <p v-else>No validated live state yet. The backend must provide /api/v1/simulation/state (schema 1, World schema 12) on this origin.</p>
  </div>
</template>

<style scoped>
.live { overflow-wrap: anywhere; }
header, section, main { display: grid; gap: 0.8rem; }
section { border: 1px solid var(--line); border-radius: var(--radius); padding: 1rem; }
main { gap: 1.25rem; }
.badge { color: var(--teal-300); }
.identity { font-family: var(--mono); font-size: 0.8rem; }
.controls { display: flex; gap: 0.65rem; flex-wrap: wrap; align-items: end; }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; }
.error, .confirmation { padding: 0.8rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
pre { max-height: 30rem; overflow: auto; font-size: 0.8rem; }
details { border-top: 1px solid var(--line); padding-top: 0.5rem; }
.live :deep(button), input, select { color: var(--ink); background: var(--navy-750); border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 0.4rem 0.6rem; font: inherit; }
.live :deep(button) { cursor: pointer; }
.live :deep(button:disabled), input:disabled { cursor: not-allowed; opacity: 0.5; }
input { max-width: 18rem; }
</style>
