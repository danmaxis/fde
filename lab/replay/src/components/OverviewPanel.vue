<script setup lang="ts">
import { computed } from 'vue'

import { numericText, quantityText } from '../format'
import type { ReplayDocument } from '../model/replay'
import type { FrameSelection, OverviewView, Trends } from '../model/projections'
import TrendChart from './TrendChart.vue'

const props = defineProps<{
  document: ReplayDocument
  selection: FrameSelection
  overview: OverviewView
  trends: Trends
}>()

const scale = computed(() => props.document.quantityScale)
const fuelUnit = computed(() => props.document.labels.resources['2'] ?? 'Fuel')
const creditsUnit = computed(() => props.document.labels.resources['3'] ?? 'Credits')

const legalSummary = computed(() => {
  const states = props.overview.legalStates
  if (states.length === 0) return []
  const custody = states.filter((entry) => entry.legalStatus === 'detained')
  const convicted = states.filter((entry) => entry.legalStatus === 'convicted')
  return [
    {
      label: 'In custody',
      people: custody,
      hint: 'Custody alone is not a finding of guilt in the export.',
    },
    {
      label: 'Convicted',
      people: convicted,
      hint: 'A recorded conviction is an established finding, not mere custody.',
    },
  ].filter((group) => group.people.length > 0)
})

const bucketRows = computed(() => [
  { key: 'available', label: 'Available', value: props.overview.depotFuel.available },
  { key: 'reserved', label: 'Reserved', value: props.overview.depotFuel.reserved },
  { key: 'inTransit', label: 'In transit', value: props.overview.depotFuel.inTransit },
  { key: 'inaccessible', label: 'Inaccessible', value: props.overview.depotFuel.inaccessible },
])
</script>

<template>
  <section class="overview" aria-labelledby="overview-heading">
    <div class="overview__head">
      <h2 id="overview-heading">Overview</h2>
      <p class="hint">Values as recorded for tick {{ selection.frame.tick }} · step {{ selection.position }}</p>
    </div>

    <div class="grid">
      <article class="metric metric--wide">
        <h3>Depot fuel</h3>
        <p class="metric__value mono">
          {{ quantityText(overview.depotFuel.available, scale) }}
          <span class="unit">{{ fuelUnit }}</span>
          <span class="metric__sub">available</span>
        </p>
        <dl class="buckets">
          <div v-for="bucket in bucketRows" :key="bucket.key">
            <dt>{{ bucket.label }}</dt>
            <dd class="mono">{{ quantityText(bucket.value, scale) }}</dd>
          </div>
          <div class="buckets__total">
            <dt>Total</dt>
            <dd class="mono">{{ quantityText(overview.depotFuel.total, scale) }}</dd>
          </div>
        </dl>
        <p v-if="!overview.depotFuel.known" class="unknown-note">
          No fuel balance recorded for the depot account in this frame — shown as unknown, not zero.
        </p>
      </article>

      <article class="metric">
        <h3>Patrol potential</h3>
        <p class="metric__value mono">
          {{ numericText(overview.patrolPotential) }}
          <span class="metric__sub">patrols / assessment</span>
        </p>
        <div v-if="overview.patrolBottlenecks.length > 0" class="binding">
          <p class="binding__label">Binding bottlenecks</p>
          <ul>
            <li v-for="(bottleneck, index) in overview.patrolBottlenecks" :key="index">
              {{ bottleneck.label }}
            </li>
          </ul>
        </div>
        <p v-else-if="overview.patrolPotential.kind === 'known'" class="binding__none">
          No binding bottleneck recorded in this frame.
        </p>
        <p v-else class="unknown-note">The export records no patrol assessment for this frame.</p>
      </article>

      <article class="metric">
        <h3>Independent credits</h3>
        <p class="metric__value mono">
          {{ quantityText(overview.independentCredits, scale) }}
          <span class="unit">{{ creditsUnit }}</span>
        </p>
        <p class="metric__sub metric__sub--block">
          Wallet of an unaffiliated person, kept separate from any organization budget.
        </p>
        <p v-if="overview.independentCredits.kind !== 'known'" class="unknown-note">
          No independent wallet balance recorded — unknown, not zero.
        </p>
      </article>

      <article class="metric metric--wide">
        <h3>Director legal state</h3>
        <ul v-if="overview.legalStates.length > 0" class="legal">
          <li v-for="entry in overview.legalStates" :key="entry.personId">
            <span class="legal__name">{{ entry.name }}</span>
            <span class="legal__state" :data-state="entry.legalStatus">{{ entry.label }}</span>
            <span class="legal__guilt">
              {{
                entry.guilt === 'established'
                  ? 'Guilt established'
                  : entry.guilt === 'not_established'
                    ? 'Guilt not established'
                    : 'Guilt unknown'
              }}
            </span>
          </li>
        </ul>
        <p v-else class="unknown-note">No people recorded in this frame.</p>

        <div v-if="legalSummary.length > 0" class="legal-summary">
          <div v-for="group in legalSummary" :key="group.label">
            <p class="legal-summary__label">{{ group.label }}: {{ group.people.length }}</p>
            <p class="legal-summary__hint">{{ group.hint }}</p>
          </div>
        </div>
      </article>

      <article class="metric metric--wide">
        <h3>Recorded trends</h3>
        <div class="charts">
          <TrendChart
            :series="trends.depotFuel"
            title="Depot fuel available"
            :scale="scale"
            chart-key="depot"
          />
          <TrendChart
            :series="trends.independentCredits"
            title="Independent credits"
            :scale="scale"
            chart-key="credits"
          />
          <TrendChart
            :series="trends.wages"
            title="Wage rows settled (cumulative)"
            :scale="scale"
            chart-key="wages"
          />
        </div>
        <p class="hint charts__hint">
          Series are drawn strictly from the exported frames; a missing value is left as a gap.
        </p>
      </article>
    </div>

    <ul v-if="overview.notes.length > 0" class="notes" aria-label="Data notes">
      <li v-for="(note, index) in overview.notes" :key="index">{{ note }}</li>
    </ul>
  </section>
</template>

<style scoped>
.overview {
  display: flex;
  flex-direction: column;
  gap: 0.65rem;
}

.overview__head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.3rem 0.75rem;
}

h2 {
  font-size: 0.78rem;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: var(--teal-300);
}

.hint {
  font-size: 0.76rem;
  color: var(--ink-muted);
}

.grid {
  display: grid;
  gap: 0.7rem;
  grid-template-columns: repeat(auto-fit, minmax(min(15.5rem, 100%), 1fr));
}

.metric {
  display: flex;
  flex-direction: column;
  gap: 0.45rem;
  padding: 0.8rem 0.9rem;
  background: var(--navy-800);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  min-width: 0;
}

.metric--wide {
  grid-column: span 1;
}

@media (min-width: 900px) {
  .metric--wide {
    grid-column: span 2;
  }
}

h3 {
  font-size: 0.72rem;
  letter-spacing: 0.12em;
  text-transform: uppercase;
  color: var(--ink-muted);
  font-weight: 600;
}

.metric__value {
  font-size: 1.5rem;
  font-weight: 600;
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.4rem;
}

.unit {
  font-size: 0.78rem;
  color: var(--teal-300);
  font-family: var(--sans);
  letter-spacing: 0.04em;
}

.metric__sub {
  font-size: 0.72rem;
  color: var(--ink-muted);
  font-family: var(--sans);
}

.metric__sub--block {
  display: block;
}

.buckets {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(6rem, 100%), 1fr));
  gap: 0.35rem 0.8rem;
  margin: 0;
}

.buckets div {
  display: flex;
  flex-direction: column;
}

.buckets dt {
  font-size: 0.66rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.buckets dd {
  margin: 0;
  font-size: 0.86rem;
  color: var(--ink-soft);
}

.buckets__total {
  border-top: 1px solid var(--line-soft);
  padding-top: 0.3rem;
}

.buckets__total dd {
  color: var(--ink);
  font-weight: 600;
}

.binding__label {
  font-size: 0.66rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--amber-400);
  margin-bottom: 0.2rem;
}

.binding ul {
  margin: 0;
  padding-left: 1.05rem;
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
  font-size: 0.85rem;
}

.binding__none {
  font-size: 0.8rem;
  color: var(--ink-muted);
}

.unknown-note {
  font-size: 0.78rem;
  color: var(--amber-300);
  border-left: 2px solid var(--amber-600);
  padding-left: 0.5rem;
}

.legal {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
}

.legal li {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.25rem 0.6rem;
  font-size: 0.85rem;
  padding: 0.25rem 0;
  border-bottom: 1px solid var(--line-soft);
}

.legal li:last-child {
  border-bottom: none;
}

.legal__name {
  font-weight: 600;
}

.legal__state {
  font-size: 0.75rem;
  padding: 0.1rem 0.4rem;
  border-radius: 999px;
  border: 1px solid var(--line);
  color: var(--ink-soft);
}

.legal__state[data-state='detained'] {
  color: var(--amber-300);
  border-color: color-mix(in srgb, var(--amber-400) 45%, transparent);
  background: color-mix(in srgb, var(--amber-400) 8%, var(--navy-800));
}

.legal__state[data-state='convicted'] {
  color: var(--danger-300);
  border-color: color-mix(in srgb, var(--danger-500) 50%, transparent);
  background: color-mix(in srgb, var(--danger-500) 10%, var(--navy-800));
}

.legal__state[data-state='free'],
.legal__state[data-state='acquitted'] {
  color: var(--ok-400);
  border-color: color-mix(in srgb, var(--ok-400) 35%, transparent);
}

.legal__state[data-state='unknown'] {
  color: var(--ink-muted);
}

.legal__guilt {
  font-size: 0.74rem;
  color: var(--ink-muted);
  margin-left: auto;
}

.legal-summary {
  display: flex;
  flex-wrap: wrap;
  gap: 0.6rem 1.4rem;
  border-top: 1px solid var(--line-soft);
  padding-top: 0.45rem;
}

.legal-summary__label {
  font-size: 0.76rem;
  color: var(--ink-soft);
  font-weight: 600;
}

.legal-summary__hint {
  font-size: 0.72rem;
  color: var(--ink-muted);
  max-width: 22rem;
}

.charts {
  display: grid;
  gap: 0.9rem 1.4rem;
  grid-template-columns: repeat(auto-fit, minmax(min(13rem, 100%), 1fr));
}

.charts__hint {
  margin-top: 0.2rem;
}

.notes {
  margin: 0;
  padding: 0.5rem 0.75rem 0.5rem 1.6rem;
  border: 1px dashed var(--line);
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
  font-size: 0.78rem;
  color: var(--ink-soft);
}
</style>
