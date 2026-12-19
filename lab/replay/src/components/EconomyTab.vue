<script setup lang="ts">
/**
 * Economy tab. The detailed read-only economy and scheduled-work panels are kept
 * unchanged; they now live behind collapsible groups so a 40 000 px page becomes
 * a short one. Collapsing is presentation only and never hides data from the text
 * alternative inside each panel.
 */
import { ref } from 'vue'

import EconomyPanel from './EconomyPanel.vue'
import AllegiancePanel from './AllegiancePanel.vue'
import RecoveryPanel from './RecoveryPanel.vue'
import ScheduledWorkPanel from './ScheduledWorkPanel.vue'
import type { ScheduledWorkEventView } from '../model/projections'

defineProps<{
  world: Record<string, unknown>
  events: readonly unknown[]
  quantityScale: number
  /** What the regime keeps beside the world, where the snapshot gives it. */
  regimeState?: unknown
  cursorTick?: number | null
  /** "Only records at cursor", shared by both panels on this tab. */
  onlyAtCursor?: boolean
  /** The returned-window boundary notice, passed to both panels unchanged. */
  cursorNotice?: string | null
}>()
const emit = defineEmits<{
  'select-event': [event: ScheduledWorkEventView]
  'select-tick': [tick: number | null]
}>()

// Both groups start collapsed: the tab's job is to offer the detail, not to
// render 20 000 px of it before the operator asks. Opening is one click, and
// nothing is hidden from the text alternative inside each panel.
const open = ref({ economy: false, work: false, recovery: false })
</script>

<template>
  <div class="economy-tab">
    <details class="group" :open="open.economy" @toggle="open.economy = ($event.target as HTMLDetailsElement).open">
      <summary>
        <span class="group__title">Accounts, ledger, capacity and logistics</span>
        <span class="group__hint">Stocks against capacity, contracts and recorded movements</span>
      </summary>
      <EconomyPanel
        :world="world"
        :events="events"
        :quantity-scale="quantityScale"
        :cursor-tick="cursorTick"
        :cursor-notice="cursorNotice ?? null"
        :only-at-cursor="onlyAtCursor ?? false"
        @select-tick="emit('select-tick', $event)"
        @select-event="emit('select-event', $event)"
      />
    </details>

    <details class="group" :open="open.work" @toggle="open.work = ($event.target as HTMLDetailsElement).open">
      <summary>
        <span class="group__title">Scheduled work — production and maintenance</span>
        <span class="group__hint">Schedules, progress against capacity and recorded blocks</span>
      </summary>
      <ScheduledWorkPanel
        :world="world"
        :events="events"
        :quantity-scale="quantityScale"
        :cursor-tick="cursorTick"
        :cursor-notice="cursorNotice ?? null"
        :only-at-cursor="onlyAtCursor ?? false"
        @select-tick="emit('select-tick', $event)"
        @select-event="emit('select-event', $event)"
      />
    </details>

    <details class="group" :open="open.recovery" @toggle="open.recovery = ($event.target as HTMLDetailsElement).open">
      <summary>
        <span class="group__title">Debts and recovery</span>
        <span class="group__hint">Debts, takings by force, injuries, bondage, robberies and the collector</span>
      </summary>
      <RecoveryPanel :world="world" :events="events" :quantity-scale="quantityScale" :regime-state="regimeState" />
      <AllegiancePanel :world="world" :events="events" :quantity-scale="quantityScale" :regime-state="regimeState" />
    </details>
  </div>
</template>

<style scoped>
.economy-tab { display: grid; gap: 0.8rem; min-width: 0; }
.group { border: 1px solid var(--line); border-radius: var(--radius); padding: 0.4rem 0.7rem 0.7rem; min-width: 0; }
.group > summary {
  cursor: pointer;
  display: flex;
  flex-wrap: wrap;
  gap: 0.3rem 0.7rem;
  align-items: baseline;
  padding: 0.35rem 0;
  list-style-position: inside;
}
.group__title { font-weight: 620; }
.group__hint { font-size: 0.74rem; color: var(--ink-muted); }
.group[open] > summary { border-bottom: 1px solid var(--line-soft); margin-bottom: 0.6rem; }
</style>
