<script setup lang="ts">
/**
 * Resource flow bars per organization and resource over a tick window, from
 * recorded ledger rows. Each measure is labelled and carries its number; a
 * transfer is shown once on each side, and native production is not doubled.
 */
import { computed } from 'vue'

import Bar from './Bar.vue'
import StateChip from './StateChip.vue'
import { formatQuantity } from '../model/quantity'
import type { ResourceFlows } from '../model/correlation'

const props = defineProps<{ flows: ResourceFlows; quantityScale: number }>()
const emit = defineEmits<{ 'select-tick': [tick: number | null] }>()

const empty = computed(() => props.flows.organizations.length === 0)
const measures = [
  { key: 'produced', label: 'Production' },
  { key: 'consumed', label: 'Consumption' },
  { key: 'transferredIn', label: 'Transferred in' },
  { key: 'transferredOut', label: 'Transferred out' },
] as const

function text(value: number): string {
  return formatQuantity(value, props.quantityScale)
}

function maxFor(resources: readonly { produced: number, consumed: number, transferredIn: number, transferredOut: number }[]): number {
  return Math.max(1, ...resources.flatMap((entry) =>
    [entry.produced, entry.consumed, entry.transferredIn, entry.transferredOut]))
}
</script>

<template>
  <section class="flows" aria-labelledby="flows-heading" data-testid="resource-flows">
    <h3 id="flows-heading">Resource flows</h3>
    <p class="flows__hint">
      Summed from recorded ledger movements
      <template v-if="flows.window">between ticks {{ flows.window.tickMin }} and {{ flows.window.tickMax }}</template>.
      Native production is counted once; a transfer appears on both sides.
    </p>
    <p v-if="!flows.known" class="flows__unknown" role="status">
      This snapshot records no economy, so recorded flows are unknown.
    </p>
    <p v-else-if="empty" class="flows__unknown" role="status">
      <StateChip state="zero" text="0" /> no ledger movement is recorded in this tick window.
    </p>
    <div v-else class="flows__groups">
      <article v-for="organization in flows.organizations" :key="organization.organizationId"
        class="flows__org" :data-organization="organization.organizationId">
        <h4>
          <span v-if="organization.organizationName">{{ organization.organizationName }}</span>
          <span v-else>Organization {{ organization.organizationId }}</span>
        </h4>
        <div v-for="resource in organization.resources" :key="resource.resourceId" class="flows__resource"
          :data-resource="resource.resourceId">
          <p class="flows__resource-label">{{ resource.resourceLabel }}</p>
          <Bar v-for="measure in measures" :key="measure.key" :label="measure.label"
            :value="resource[measure.key]" :max="maxFor(organization.resources)"
            :text="text(resource[measure.key])" />
        </div>
      </article>
    </div>
    <button type="button" class="flows__cursor" :disabled="flows.window === null"
      @click="emit('select-tick', flows.window?.tickMax ?? null)">
      Select tick {{ flows.window?.tickMax ?? 'unknown' }}
    </button>
    <ul class="flows__notes" role="list">
      <li v-for="note in flows.notes" :key="note">{{ note }}</li>
    </ul>
  </section>
</template>

<style scoped>
.flows { display: grid; gap: 0.5rem; min-width: 0; }
h3 { font-size: 0.76rem; letter-spacing: 0.08em; text-transform: uppercase; color: var(--ink-soft); }
h4 { font-size: 0.8rem; color: var(--ink); }
.flows__hint { font-size: 0.74rem; color: var(--ink-muted); }
.flows__unknown { font-size: 0.78rem; color: var(--state-unknown); }
.flows__groups { display: grid; gap: 0.8rem; grid-template-columns: repeat(auto-fit, minmax(min(18rem, 100%), 1fr)); }
.flows__org { display: grid; gap: 0.4rem; padding: 0.6rem; border: 1px solid var(--line); border-radius: var(--radius); min-width: 0; }
.flows__resource { display: grid; gap: 0.25rem; }
.flows__resource-label { font-size: 0.72rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--teal-300); }
.flows__cursor { justify-self: start; font-size: 0.78rem; }
.flows__notes { margin: 0; padding-left: 1.1rem; font-size: 0.72rem; color: var(--ink-muted); }
button { font: inherit; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line);
  border-radius: var(--radius-sm); padding: 0.28rem 0.55rem; cursor: pointer; }
button:disabled { cursor: not-allowed; opacity: 0.5; }
</style>
