<script setup lang="ts">
/**
 * Read-only "People of several organizations" view.
 *
 * What the regime recorded of them, in words, and for one person picked
 * what they know of the others at this snapshot: memberships that are open
 * or that they found out, the secret ones they do not know of, and how
 * loyal they take each to be against what the record says. The panel
 * decides nothing; it reads the World as core does.
 */
import { computed, ref, watch } from 'vue'

import { describeAllegianceAct, describeStanding, readAllegianceActs, readBeliefs, readStanding, STANDING_KEYS, type BeliefView, type StandingKey } from '../model/allegiance'
import { formatQuantity } from '../model/quantity'

const props = withDefaults(defineProps<{
  /** Serialized World (replay frame or live snapshot); may be unreadable. */
  world: unknown
  /** Runtime-recorded event window. */
  events?: readonly unknown[]
  quantityScale: number
  /** The events were not saved all the way to here: an empty list is unknown, not none. */
  eventsUnknown?: boolean
  /** The person whose knowledge is shown first. */
  observer?: number | null
  /** The snapshot's `scenario.regime_state`; absent where the source does not give it. */
  regimeState?: unknown
}>(), { events: () => [], eventsUnknown: false, observer: null, regimeState: undefined })

const picked = ref<number | null>(props.observer)
watch(() => props.observer, (value) => { picked.value = value })

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : null
}
const organizations = computed(() => record(record(record(props.world)?.institutions)?.organizations) ?? {})
const name = (id: number | null) => {
  if (id === null) return 'an organization'
  const named = record(organizations.value[String(id)])?.name
  return typeof named === 'string' ? `${named} (Organization ${id})` : `Organization ${id}`
}
const amount = (scaled: number) => formatQuantity(scaled, props.quantityScale)

const acts = computed(() => readAllegianceActs(props.events))
const standing = computed(() => readStanding(props.regimeState))
const MISSING: Record<StandingKey, string> = {
  holds: 'organizations controlled from inside',
  coups: 'coups',
  breakaways: 'organizations founded out of another',
  breakaway_denials: 'foundings denied',
  bent: 'cases bent',
  loyalty_tests: 'loyalty under trial',
}
const missing = computed(() => standing.value.unknown.map((key) => MISSING[key]).join(', '))
const people = computed(() => {
  const all = record(record(props.world)?.people)
  return all === null ? null : Object.keys(all).filter((key) => /^\d+$/.test(key)).map(Number).sort((a, b) => a - b)
})
const beliefs = computed(() => picked.value === null ? null : readBeliefs(props.world, picked.value))

const memberships = (row: BeliefView) => [
  ...row.known.map((known) => `${name(known.organization)}, ${known.secret ? `in secret, found out at tick ${known.since}` : 'openly'}`),
  ...row.hidden.map((hidden) => `does not know: ${name(hidden.organization)}, in secret`),
]
</script>

<template>
  <section class="allegiance" aria-labelledby="allegiance-title">
    <h2 id="allegiance-title">People of several organizations</h2>
    <p v-if="acts.acts.length === 0 && eventsUnknown" class="panel-lead">
      This file saved no such events for this frame: what happened is not known here.
    </p>
    <p v-else-if="acts.acts.length === 0" class="panel-lead">
      No act of people of several organizations was recorded up to here.
    </p>
    <ul v-else>
      <li v-for="(row, index) in acts.acts" :key="index">Tick {{ row.tick }} · {{ describeAllegianceAct(row, name, amount) }}</li>
    </ul>
    <p v-if="acts.skipped > 0" class="allegiance__note">{{ acts.skipped }} recorded rows could not be read.</p>

    <h3>What stands</h3>
    <p v-if="standing.unknown.length === STANDING_KEYS.length" class="panel-lead">
      This snapshot gives no regime state: what stands is not known here.
    </p>
    <template v-else>
      <p v-if="standing.rows.length === 0 && standing.unknown.length === 0" class="panel-lead">
        No organization is controlled from inside, founded out of another or plotted against, and no case was bent.
        Nobody's loyalty is being tried.
      </p>
      <ul v-else-if="standing.rows.length > 0">
        <li v-for="(row, index) in standing.rows" :key="index">{{ describeStanding(row, name) }}</li>
      </ul>
      <p v-if="standing.unknown.length > 0" class="allegiance__note">Not known here: {{ missing }}.</p>
      <p v-if="standing.skipped > 0" class="allegiance__note">{{ standing.skipped }} saved records could not be read.</p>
    </template>

    <h3>Who knows what</h3>
    <p v-if="people === null" class="panel-lead">This snapshot records no people: who knows what is not known here.</p>
    <template v-else>
      <label class="allegiance__pick">
        Person
        <select v-model.number="picked">
          <option :value="null">nobody picked</option>
          <option v-for="id in people" :key="id" :value="id">Person {{ id }}</option>
        </select>
      </label>
      <p v-if="beliefs === null || beliefs.observer === null" class="panel-lead">
        Pick a person to see what they know of the others.
      </p>
      <template v-else>
        <p class="panel-lead">
          What Person {{ beliefs.observer.person }} knows at this snapshot<template v-if="!beliefs.observer.alive">:
            they are dead, and the dead know nothing</template>. An open membership is known to everybody; a secret
          one only to whoever found it out.
        </p>
        <div class="allegiance__scroll">
          <table>
            <thead>
              <tr><th>Person</th><th>Main organization</th><th>Other memberships</th><th>Loyalty to the main one</th></tr>
            </thead>
            <tbody>
              <tr v-for="row in beliefs.rows" :key="row.person" :data-alive="row.alive">
                <td>Person {{ row.person }}<span v-if="!row.alive"> (dead)</span></td>
                <td>{{ row.main === null ? 'none' : name(row.main) }}</td>
                <td>
                  <span v-if="memberships(row).length === 0">none known, none hidden</span>
                  <span v-for="(line, index) in memberships(row)" v-else :key="index" class="allegiance__line">{{ line }}</span>
                </td>
                <td>
                  <span v-if="row.seenLoyalty === null">no main organization</span>
                  <span v-else>takes them to be {{ row.seenLoyalty }} loyal (they are {{ row.loyalty }})</span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
        <p v-if="beliefs.skipped > 0" class="allegiance__note">{{ beliefs.skipped }} recorded rows could not be read.</p>
      </template>
    </template>
  </section>
</template>

<style scoped>
.allegiance { display: grid; gap: 0.6rem; min-width: 0; }
.allegiance__note { color: var(--ink-muted); }
.allegiance__scroll { overflow-x: auto; min-width: 0; }
.allegiance__pick { display: flex; gap: 0.5rem; align-items: center; }
.allegiance__line { display: block; }
table { border-collapse: collapse; font-size: 0.85rem; }
th, td { text-align: left; padding: 0.25rem 0.6rem; border-bottom: 1px solid var(--line); vertical-align: top; }
tr[data-alive='false'] { color: var(--ink-muted); }
ul { display: grid; gap: 0.3rem; padding-left: 1.2rem; }
</style>
