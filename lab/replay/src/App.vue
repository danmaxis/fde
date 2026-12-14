<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef, watch } from 'vue'

import AccountsPanel from './components/AccountsPanel.vue'
import AppHeader from './components/AppHeader.vue'
import EvidencePanel from './components/EvidencePanel.vue'
import InspectorPanel from './components/InspectorPanel.vue'
import LoadError from './components/LoadError.vue'
import LiveSimulation from './components/LiveSimulation.vue'
import OverviewPanel from './components/OverviewPanel.vue'
import ReplayDebts from './components/ReplayDebts.vue'
import ReplayMapTab from './components/ReplayMapTab.vue'
import ReplayTabs from './components/ReplayTabs.vue'
import ReplayTopBar from './components/ReplayTopBar.vue'
import ScheduledWorkPanel from './components/ScheduledWorkPanel.vue'
import type { MapSelection, SelectionIntent } from './model/mapSelection'
import { parseReplayDocument, type ReplayDocument } from './model/replay'
import { resolveReplaySource } from './model/replaySource'
import {
  buildTrends,
  readAccounts,
  readContractStatus,
  readEvidence,
  readOffices,
  readOverview,
  readPeople,
  readShipments,
  selectFrame,
  stepFrameIndex,
} from './model/projections'
import {
  frameIndexAtDifferentTick,
  parseReplayHash,
  replayHash,
  resolveReplayAction,
  type ReplayTab,
} from './model/replayShell'

/**
 * Replay remains the default; live mode never fetches a recorded document.
 * `?replay=lab` selects the recorded laboratory run, and any other value is a
 * load error that names the parameter rather than a silent fallback.
 */
const REPLAY_BASE = import.meta.env.BASE_URL.replace(/\/$/, '')
const liveMode = new URLSearchParams(window.location.search).get('mode') === 'live'

type LoadState =
  | { readonly kind: 'loading' }
  | { readonly kind: 'ready'; readonly document: ReplayDocument }
  | { readonly kind: 'error'; readonly errors: readonly string[] }

const state = shallowRef<LoadState>({ kind: 'loading' })
/** The hash is the source of truth for the tab and the frame position. */
const tab = ref<ReplayTab>(parseReplayHash(window.location.hash, 1).tab)
const frameIndex = ref(0)
const selectedAccountId = ref<number | null>(null)
const selectedPersonId = ref<number | null>(null)
/**
 * The recorded map's tile selection is presentation state. It shares the person
 * selection with the other replay panels, so the map and the inspector never
 * disagree about who is selected.
 */
const selectedTile = ref<MapSelection['tile']>(null)
/**
 * Recorded playback is owned here, not inside the timeline, so the space
 * shortcut and the Replay button drive exactly one timer. It only walks the
 * frames the exporter wrote; nothing is fetched or simulated.
 */
const playing = ref(false)
const PLAY_INTERVAL_MS = 1200
let playTimer: ReturnType<typeof setInterval> | null = null

function stopPlayback(): void {
  playing.value = false
  if (playTimer !== null) {
    clearInterval(playTimer)
    playTimer = null
  }
}

function togglePlayback(): void {
  if (playing.value) {
    stopPlayback()
    return
  }
  if (!document.value || !selection.value) return
  // Restarting from the last frame is an explicit navigation action, not a
  // simulated play: the frames are already recorded.
  if (selection.value.isLast) frameIndex.value = 0
  playing.value = true
  playTimer = setInterval(() => {
    if (!document.value || !selection.value || selection.value.isLast) {
      stopPlayback()
      return
    }
    frameIndex.value = stepFrameIndex(frameIndex.value, 1, document.value.frames.length)
  }, PLAY_INTERVAL_MS)
}

async function load(): Promise<void> {
  state.value = { kind: 'loading' }
  const source = resolveReplaySource(window.location.search)
  if (!source.ok) {
    state.value = { kind: 'error', errors: [source.error] }
    return
  }
  const replayUrl = `${REPLAY_BASE}/${source.file}`
  try {
    const response = await fetch(replayUrl, { headers: { accept: 'application/json' } })
    if (!response.ok) {
      state.value = {
        kind: 'error',
        errors: [`GET ${replayUrl} returned HTTP ${response.status} ${response.statusText}`.trim()],
      }
      return
    }
    const payload: unknown = await response.json()
    const parsed = parseReplayDocument(payload)
    if (!parsed.ok) {
      state.value = { kind: 'error', errors: parsed.errors }
      return
    }
    // A deep link may name a tab and a frame; the frame is clamped to what the
    // export actually recorded, never invented to satisfy the hash.
    const restored = parseReplayHash(window.location.hash, parsed.document.frames.length)
    tab.value = restored.tab
    frameIndex.value = restored.frame - 1
    selectedAccountId.value = null
    selectedPersonId.value = null
    selectedTile.value = null
    state.value = { kind: 'ready', document: parsed.document }
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    state.value = {
      kind: 'error',
      errors: [`Could not fetch or decode ${replayUrl}: ${detail}`],
    }
  }
}

const document = computed<ReplayDocument | null>(() =>
  state.value.kind === 'ready' ? state.value.document : null,
)

const selection = computed(() =>
  document.value ? selectFrame(document.value, frameIndex.value) : null,
)

const overview = computed(() =>
  document.value && selection.value ? readOverview(document.value, selection.value.frame) : null,
)

const accounts = computed(() =>
  document.value && selection.value ? readAccounts(selection.value.frame, document.value) : [],
)

const people = computed(() =>
  document.value && selection.value ? readPeople(selection.value.frame, document.value) : [],
)

const offices = computed(() =>
  document.value && selection.value ? readOffices(selection.value.frame, document.value) : [],
)

const contracts = computed(() =>
  document.value && selection.value
    ? readContractStatus(selection.value.frame, document.value)
    : [],
)

const shipments = computed(() =>
  document.value && selection.value ? readShipments(selection.value.frame, document.value) : [],
)

const evidence = computed(() =>
  document.value && selection.value
    ? readEvidence(selection.value.frame, document.value)
    : { ledgerRows: [], missingLedgerIds: [], receipts: [] },
)

const trends = computed(() => (document.value ? buildTrends(document.value) : null))

function selectFrameIndex(index: number): void {
  if (!document.value) return
  frameIndex.value = selectFrame(document.value, index).position - 1
}

function stepFrame(delta: number): void {
  if (!document.value) return
  frameIndex.value = stepFrameIndex(frameIndex.value, delta, document.value.frames.length)
}

function syncHash(): void {
  const total = document.value?.frames.length ?? 1
  const next = replayHash({
    tab: tab.value,
    frame: Math.min(total, Math.max(1, frameIndex.value + 1)),
  })
  if (window.location.hash !== next) {
    window.history.replaceState(
      null,
      '',
      `${window.location.pathname}${window.location.search}${next}`,
    )
  }
}

function selectTab(next: ReplayTab): void {
  if (tab.value === next) return
  tab.value = next
  // Tabs replace their panel, so focus follows the change to the new heading.
  void nextTick(() => {
    const heading = window.document.getElementById(`panel-${next}-heading`)
    if (heading) heading.focus()
  })
}

/** Apply the map's presentation selection; it never carries a command. */
function applyMapIntent(intent: SelectionIntent): void {
  if (intent.kind === 'clear') {
    selectedPersonId.value = null
    selectedTile.value = null
    return
  }
  if (intent.kind === 'select-person') {
    selectedPersonId.value = intent.person
    selectedTile.value = null
    return
  }
  selectedPersonId.value = null
  selectedTile.value = intent.tile
}

function onHashChange(): void {
  const parsed = parseReplayHash(window.location.hash, document.value?.frames.length ?? 1)
  tab.value = parsed.tab
  frameIndex.value = parsed.frame - 1
}

function onKeydown(event: KeyboardEvent): void {
  const action = resolveReplayAction(
    event as unknown as Parameters<typeof resolveReplayAction>[0],
  )
  if (action === null) return
  event.preventDefault()
  if (action.kind === 'tab') { selectTab(action.tab); return }
  if (action.kind === 'play') { togglePlayback(); return }
  if (action.kind === 'frame-step') { stepFrame(action.delta); return }
  // `[` and `]` move between frames whose ticks differ; the frame's tick is the
  // replay cursor, and this is presentation only: no request, hash keeps `frame`.
  if (action.kind === 'tick-step') {
    if (!document.value) return
    frameIndex.value = frameIndexAtDifferentTick(document.value.frames, frameIndex.value,
      action.direction)
  }
}

watch([tab, frameIndex], syncHash)
watch(document, () => stopPlayback())
watch(() => selection.value?.isLast, (isLast) => { if (isLast === true) stopPlayback() })

onMounted(() => {
  if (liveMode) return
  window.addEventListener('keydown', onKeydown)
  window.addEventListener('hashchange', onHashChange)
  void load()
})

onBeforeUnmount(() => {
  stopPlayback()
  window.removeEventListener('keydown', onKeydown)
  window.removeEventListener('hashchange', onHashChange)
})
</script>

<template>
  <LiveSimulation v-if="liveMode" />
  <template v-else>
  <a class="skip-link" href="#main">Skip to replay content</a>

  <div class="shell replay">
    <nav aria-label="Viewer mode">Read-only scripted replay · <a href="?mode=live">Open live simulation (requires backend)</a></nav>
    <template v-if="state.kind === 'loading'">
      <p class="loading" role="status">Loading recorded replay …</p>
    </template>

    <template v-else-if="state.kind === 'error'">
      <LoadError :errors="state.errors" @retry="load" />
    </template>

    <template v-else-if="document && selection && overview && trends">
      <AppHeader :document="document" />

      <ReplayTopBar
        :document="document"
        :selection="selection"
        :playing="playing"
        @select="selectFrameIndex"
        @step="stepFrame"
        @toggle="togglePlayback"
      />

      <ReplayTabs :tab="tab" @select="selectTab" />

      <main id="main">
        <section
          v-show="tab === 'overview'"
          id="panel-overview"
          role="tabpanel"
          aria-labelledby="panel-overview-heading"
          class="panel-wrap"
          tabindex="-1"
        >
          <h1 id="panel-overview-heading" tabindex="-1">Overview</h1>
          <OverviewPanel
            :document="document"
            :selection="selection"
            :overview="overview"
            :trends="trends"
          />
        </section>

        <section
          v-show="tab === 'accounts'"
          id="panel-accounts"
          role="tabpanel"
          aria-labelledby="panel-accounts-heading"
          class="panel-wrap"
          tabindex="-1"
        >
          <h1 id="panel-accounts-heading" tabindex="-1">Accounts</h1>
          <AccountsPanel
            :document="document"
            :accounts="accounts"
            :selected-account-id="selectedAccountId"
            @select-account="selectedAccountId = $event"
          />
          <ReplayDebts :frame="selection.frame" :frames="document.frames" :quantity-scale="document.quantityScale" />
        </section>

        <section
          v-show="tab === 'inspector'"
          id="panel-inspector"
          role="tabpanel"
          aria-labelledby="panel-inspector-heading"
          class="panel-wrap"
          tabindex="-1"
        >
          <h1 id="panel-inspector-heading" tabindex="-1">Inspector</h1>
          <InspectorPanel
            :document="document"
            :people="people"
            :offices="offices"
            :contracts="contracts"
            :shipments="shipments"
            :selected-person-id="selectedPersonId"
            :selected-account-id="selectedAccountId"
            @select-person="selectedPersonId = $event"
          />
        </section>

        <section
          v-show="tab === 'scheduled-work'"
          id="panel-scheduled-work"
          role="tabpanel"
          aria-labelledby="panel-scheduled-work-heading"
          class="panel-wrap"
          tabindex="-1"
        >
          <h1 id="panel-scheduled-work-heading" tabindex="-1">Scheduled work</h1>
          <p class="panel-lead">
            Production receipts and local contracts recorded in this World snapshot. The
            scripted export carries no runtime event window, so no event rows are shown here.
          </p>
          <ScheduledWorkPanel
            :world="selection.frame.world"
            :labels="document.labels"
            :quantity-scale="document.quantityScale"
          />
        </section>

        <section
          v-show="tab === 'evidence'"
          id="panel-evidence"
          role="tabpanel"
          aria-labelledby="panel-evidence-heading"
          class="panel-wrap"
          tabindex="-1"
        >
          <h1 id="panel-evidence-heading" tabindex="-1">Evidence</h1>
          <EvidencePanel :document="document" :frame="selection.frame" :evidence="evidence" />
        </section>

        <section
          v-show="tab === 'map'"
          id="panel-map"
          role="tabpanel"
          aria-labelledby="panel-map-heading"
          class="panel-wrap"
          tabindex="-1"
        >
          <h1 id="panel-map-heading" tabindex="-1">Map</h1>
          <p class="panel-lead">
            The recorded map shows the region terrain, facilities and spawn placements the
            export carries. A replay records no local terrain, no local position after a move
            and no motion between frames; the quadrant says so instead of inventing them.
          </p>
          <ReplayMapTab
            :document="document"
            :frame="selection.frame"
            :selected-person="selectedPersonId"
            :selected-tile="selectedTile"
            @intent="applyMapIntent"
          />
        </section>
      </main>

      <footer class="footer">
        <p>
          Exported scenario <span class="mono">{{ document.source.scenario }}</span> · mode
          <span class="mono">{{ document.source.mode }}</span> · schema
          <span class="mono">v{{ document.schemaVersion }}</span> ·
          scale 1/{{ document.quantityScale }}
        </p>
        <p v-if="document.source.note.length > 0" class="footer__note">{{ document.source.note }}</p>
        <p class="footer__note">
          Read-only viewer: no simulation engine runs in the browser and no request mutates state.
        </p>
      </footer>
    </template>
  </div>
  </template>
</template>

<style scoped>
.loading {
  margin: 4rem auto;
  font-family: var(--mono);
  font-size: 0.85rem;
  color: var(--ink-muted);
}

.replay {
  overflow-wrap: anywhere;
}

.panel-wrap {
  display: grid;
  gap: 1.1rem;
  min-width: 0;
}

/* Grid children default to min-width:auto; a wide child must scroll inside
   itself rather than widen the page (no horizontal scroll at 390 px). */
.panel-wrap > * {
  min-width: 0;
}

.panel-wrap > h1 {
  font-size: 1rem;
  letter-spacing: 0.02em;
}

.panel-wrap > h1:focus-visible {
  box-shadow: var(--focus-ring);
  border-radius: var(--radius-sm);
}

.panel-lead {
  font-size: 0.8rem;
  color: var(--ink-muted);
  max-width: 70ch;
}

.footer {
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
  border-top: 1px solid var(--line);
  padding-top: 0.75rem;
  font-size: 0.74rem;
  color: var(--ink-muted);
}

.footer__note {
  color: var(--ink-muted);
}
</style>
