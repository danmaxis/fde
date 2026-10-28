<script setup lang="ts">
import { computed, onMounted, ref, shallowRef } from 'vue'

import AccountsPanel from './components/AccountsPanel.vue'
import AppHeader from './components/AppHeader.vue'
import EvidencePanel from './components/EvidencePanel.vue'
import InspectorPanel from './components/InspectorPanel.vue'
import LoadError from './components/LoadError.vue'
import LiveSimulation from './components/LiveSimulation.vue'
import OverviewPanel from './components/OverviewPanel.vue'
import ReplayTimeline from './components/ReplayTimeline.vue'
import ScheduledWorkPanel from './components/ScheduledWorkPanel.vue'
import { parseReplayDocument, type ReplayDocument } from './model/replay'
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

/** Replay remains the default; live mode never fetches this recorded document. */
const REPLAY_URL = `${import.meta.env.BASE_URL.replace(/\/$/, '')}/replay.json`
const liveMode = new URLSearchParams(window.location.search).get('mode') === 'live'

type LoadState =
  | { readonly kind: 'loading' }
  | { readonly kind: 'ready'; readonly document: ReplayDocument }
  | { readonly kind: 'error'; readonly errors: readonly string[] }

const state = shallowRef<LoadState>({ kind: 'loading' })
const frameIndex = ref(0)
const selectedAccountId = ref<number | null>(null)
const selectedPersonId = ref<number | null>(null)

async function load(): Promise<void> {
  state.value = { kind: 'loading' }
  try {
    const response = await fetch(REPLAY_URL, { headers: { accept: 'application/json' } })
    if (!response.ok) {
      state.value = {
        kind: 'error',
        errors: [`GET ${REPLAY_URL} returned HTTP ${response.status} ${response.statusText}`.trim()],
      }
      return
    }
    const payload: unknown = await response.json()
    const parsed = parseReplayDocument(payload)
    if (!parsed.ok) {
      state.value = { kind: 'error', errors: parsed.errors }
      return
    }
    frameIndex.value = 0
    selectedAccountId.value = null
    selectedPersonId.value = null
    state.value = { kind: 'ready', document: parsed.document }
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error)
    state.value = {
      kind: 'error',
      errors: [`Could not fetch or decode ${REPLAY_URL}: ${detail}`],
    }
  }
}

onMounted(() => { if (!liveMode) void load() })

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
</script>

<template>
  <LiveSimulation v-if="liveMode" />
  <template v-else>
  <a class="skip-link" href="#main">Skip to replay content</a>

  <div class="shell">
    <nav aria-label="Viewer mode">Read-only scripted replay · <a href="?mode=live">Open live simulation (requires backend)</a></nav>
    <template v-if="state.kind === 'loading'">
      <p class="loading" role="status">Loading recorded replay …</p>
    </template>

    <template v-else-if="state.kind === 'error'">
      <LoadError :errors="state.errors" @retry="load" />
    </template>

    <template v-else-if="document && selection && overview && trends">
      <AppHeader :document="document" :selection="selection" />

      <ReplayTimeline
        :document="document"
        :selection="selection"
        @select="selectFrameIndex"
        @step="stepFrame"
      />

      <main id="main" class="main">
        <OverviewPanel
          :document="document"
          :selection="selection"
          :overview="overview"
          :trends="trends"
        />

        <AccountsPanel
          :document="document"
          :accounts="accounts"
          :selected-account-id="selectedAccountId"
          @select-account="selectedAccountId = $event"
        />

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

        <ScheduledWorkPanel
          :world="selection.frame.world"
          :labels="document.labels"
          :quantity-scale="document.quantityScale"
        />

        <EvidencePanel :document="document" :frame="selection.frame" :evidence="evidence" />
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

.main {
  display: flex;
  flex-direction: column;
  gap: 1.25rem;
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
