<script setup lang="ts">
/**
 * Read-only daily-life view: each person's recorded activity, all six needs,
 * cumulative settlements from `world.receipts`, latest decision evidence and
 * the Stage 1 scheduled shortages. The browser projects the canonical snapshot;
 * it never decides, resumes, dispatches or retries a domain action.
 */
import { computed, ref } from 'vue'

import { labelCase, quantityText } from '../format'
import {
  pageActivityPeople,
  readActivity,
  type ActivityShortageView,
  type ActivityView,
  type PersonActivityView,
} from '../model/activity'
import type { ReplayLabels } from '../model/replay'

const props = withDefaults(
  defineProps<{
    /** Serialized World from a live snapshot or replay frame; may be unreadable. */
    world: unknown
    /** Runtime-recorded event window; never treated as complete history. */
    events?: readonly unknown[]
    /** Canonical scale for recorded quantities (live snapshots do not declare it). */
    quantityScale: number
    labels?: ReplayLabels
    /** Presentation page size; never a simulated population cap. */
    pageSize?: number
  }>(),
  {
    events: () => [],
    labels: () => ({ accounts: {}, resources: {}, people: {}, organizations: {} }),
    pageSize: 10,
  },
)

const view = computed(() => readActivity(props.world, props.events, props.labels))
const scale = computed(() => props.quantityScale)
const page = ref(0)
const pageView = computed(() => pageActivityPeople(view.value.people, page.value, props.pageSize))

function receiptTotalText(current: ActivityView): string {
  if (current.completedTotal === null) return 'Completed settlements unknown: no receipts collection was returned.'
  if (!current.receiptsComplete) {
    return `${current.completedTotal} readable completed settlement(s); ${current.receiptsMalformed} malformed receipt(s) excluded, so totals are partial.`
  }
  return `${current.completedTotal} recorded completed settlement(s) across the whole World.`
}

function completedText(person: PersonActivityView, current: ActivityView): string {
  if (person.completed.total === null) return 'Completed (world.receipts): unknown'
  const kinds = person.completed.byKind.map((entry) => `${labelCase(entry.kind)} ${entry.count}`).join(' · ')
  const partial = current.receiptsKnown && !current.receiptsComplete
    ? ' (partial: malformed receipts excluded)'
    : ''
  return `Completed (world.receipts): ${person.completed.total}${kinds.length > 0 ? ` · ${kinds}` : ''}${partial}`
}

function decisionText(person: PersonActivityView): string {
  const decision = person.latestDecision
  if (decision === null) return 'Unknown — no decision event for this person in the returned window'
  const age = decision.ageTicks === null
    ? 'staleness unknown'
    : decision.stale
      ? `stale (${decision.ageTicks} tick(s) before current)`
      : 'current tick'
  return `tick ${decision.tick ?? 'unknown'} · ${age} · ${decision.outcomeLabel}`
}

function shortageReasons(shortage: ActivityShortageView | null): string {
  if (shortage === null) return 'Unknown — no such event in the returned window; not a recorded zero.'
  if (shortage.reasons.length === 0) return 'Blocked with no reason recorded; unknown, not zero.'
  return ''
}
</script>

<template>
  <section class="panel" aria-labelledby="activity-heading" data-testid="activity-panel">
    <div class="panel__head">
      <h2 id="activity-heading">Daily life — activities and needs</h2>
      <p class="hint">
        Per-person activity, all six needs, cumulative settlements from
        <span class="mono">world.receipts</span> and the latest recorded decision evidence.
        Read-only: the browser projects the canonical snapshot and never decides, resumes, recovers or
        dispatches an action. Busy and unavailable actors are distinct from failed actions. The returned
        event window is partial; absence is unknown, never zero.
      </p>
      <p class="hint">
        Statuses: Pending settlement · Suspended · In transit journey · Completed this tick · Idle ·
        Unknown activity state.
      </p>
    </div>

    <p v-for="note in view.notes" :key="note" class="unknown-note" role="status">{{ note }}</p>

    <section class="group" aria-labelledby="activity-receipts-heading">
      <h3 id="activity-receipts-heading">Cumulative completed actions (world.receipts)</h3>
      <p class="hint">{{ receiptTotalText(view) }}</p>
      <ul v-if="view.receiptsKnown && view.actionKinds.length > 0" class="inline-list" role="list">
        <li v-for="entry in view.actionKinds" :key="entry.kind">
          <span>{{ labelCase(entry.kind) }}</span> <span class="mono">{{ entry.count }}</span>
        </li>
      </ul>
      <p v-else-if="!view.receiptsKnown" class="unknown-note">
        Receipts were not exported, so completed action totals and distributions are unknown.
      </p>
      <p v-else class="empty" role="status">No completed settlements are recorded. This is a recorded empty list.</p>
    </section>

    <section class="group" aria-labelledby="activity-people-heading">
      <h3 id="activity-people-heading">People</h3>
      <p class="hint">Page {{ pageView.page + 1 }} / {{ pageView.pages }} · {{ pageView.total }} recorded people</p>
      <p class="hint">Pagination is presentation-only; it never limits the population the runtime simulates.</p>
      <div class="pager">
        <button type="button" :disabled="pageView.page === 0" @click="page = pageView.page - 1">Previous page</button>
        <button
          type="button"
          :disabled="pageView.page + 1 >= pageView.pages"
          @click="page = pageView.page + 1"
        >Next page</button>
      </div>

      <ul v-if="pageView.entries.length > 0" class="people" role="list">
        <li
          v-for="person in pageView.entries"
          :key="person.id"
          class="person"
          :data-person="person.id"
          :data-status="person.status"
        >
          <header class="person__head">
            <strong class="mono">#{{ person.id }}</strong>
            <span>{{ person.name }}</span>
            <span class="tag" :data-status="person.status">{{ person.statusLabel }}</span>
            <span v-if="person.busy" class="tag" data-flag="busy">Busy (not a failure)</span>
            <span v-if="person.available === false" class="tag" data-flag="unavailable">
              {{ person.availabilityLabel }}
            </span>
            <span v-else-if="person.available === null" class="tag" data-flag="unknown">
              Availability unknown
            </span>
          </header>
          <p class="mono muted">Location: {{ person.locationId ?? 'unknown' }}</p>

          <p class="activity">
            <template v-if="person.journey">
              <span>
                Journey · {{ person.journey.routeId ?? 'route unknown' }} ·
                {{ person.journey.from ?? '?' }} → {{ person.journey.to ?? '?' }} ·
                {{ person.journey.status ?? 'status unknown' }}
              </span>
              <span class="muted">
                · ETA {{ person.journey.eta ?? 'unknown' }} · remaining {{ person.journey.remaining ?? 'unknown' }}
                · tick {{ person.journey.startedAt ?? 'unknown' }}
              </span>
            </template>
            <template v-else-if="person.suspended">
              <span>Suspended · {{ person.suspended.reason }}</span>
              <span class="muted">
                · activity {{ labelCase(person.suspended.kind ?? 'unknown') }}
                · interrupted tick {{ person.suspended.interruptedAt ?? 'unknown' }}
                · remaining {{ person.suspended.remaining ?? 'unknown' }}
              </span>
            </template>
            <template v-else-if="person.status === 'pending'">
              <span>Pending settlement · {{ labelCase(person.activityKind ?? 'unknown') }}</span>
              <span class="muted">
                · action ID {{ person.actionId ?? 'unknown' }}
                · remaining {{ person.remaining ?? 'unknown' }}
                · started tick {{ person.startedTick ?? 'unknown' }}
              </span>
            </template>
            <template v-else-if="person.status === 'completed'">
              <span>Completed this tick · {{ labelCase(person.activityKind ?? 'unknown') }}</span>
              <span class="muted"> · tick {{ person.lastCompleted?.tick ?? 'unknown' }}</span>
            </template>
            <template v-else-if="person.status === 'idle'">
              <span>Idle — no current activity recorded</span>
            </template>
            <template v-else>
              <span>Unknown activity state — recorded activity data is unavailable</span>
            </template>
          </p>

          <dl class="needs">
            <div v-for="need in person.needs" :key="need.key">
              <dt>{{ need.label }}</dt>
              <dd>
                <span class="mono">{{ need.value === null ? 'unknown' : need.value }}</span>
                <span v-if="need.mapping" class="muted"> · mapping {{ need.mapping }}</span>
              </dd>
            </div>
          </dl>

          <p class="completed">{{ completedText(person, view) }}</p>

          <div class="decision">
            <p><strong>Latest decision:</strong> {{ decisionText(person) }}</p>
            <ul v-if="person.latestDecision && person.latestDecision.blockers.length > 0" class="reasons" role="list">
              <li v-for="(blocker, index) in person.latestDecision.blockers" :key="`${blocker.actionId}-${index}`">
                <span class="reason">{{ blocker.label }}</span>
                <span v-if="blocker.reason && blocker.reason !== blocker.label" class="muted mono">
                  · {{ blocker.reason }}
                </span>
                <span class="muted"> · action {{ blocker.actionId ?? 'unknown' }}</span>
              </li>
            </ul>
            <p v-else-if="person.latestDecision?.rejectedRecorded" class="muted">
              The decision recorded an empty rejected list.
            </p>
            <p v-else-if="person.latestDecision" class="muted">
              No rejected candidates recorded for this decision.
            </p>
          </div>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        0 recorded people · the World snapshot did not provide a readable population.
      </p>
    </section>

    <section class="group" aria-labelledby="activity-shortages-heading">
      <h3 id="activity-shortages-heading">Scheduled block evidence</h3>
      <p class="hint">
        The last block recorded in the returned event window, with its tick and age. A later
        completion for the same schedule is shown when recorded; a block that predates the snapshot
        is historical evidence, not necessarily a current outage.
      </p>
      <article aria-labelledby="activity-production-heading">
        <h4 id="activity-production-heading">Last recorded production block (event window)</h4>
        <template v-if="view.latestProductionShortage">
          <p class="mono">
            Production · {{ view.latestProductionShortage.scheduleId ?? 'schedule unknown' }}
            · last block tick {{ view.latestProductionShortage.tick ?? 'unknown' }}
            · age {{ view.latestProductionShortage.ageTicks ?? 'unknown' }} tick(s)
            ({{ view.latestProductionShortage.stale === null ? 'staleness unknown' :
              view.latestProductionShortage.stale ? 'stale' : 'same tick as snapshot' }})
          </p>
          <p v-if="view.latestProductionShortage.laterOutcome" class="recovered">
            Later {{ view.latestProductionShortage.laterOutcome.kind }} recorded at tick
            {{ view.latestProductionShortage.laterOutcome.tick ?? 'unknown' }} for this schedule;
            the block is not necessarily current.
          </p>
          <ul v-if="view.latestProductionShortage.reasons.length > 0" class="reasons" role="list">
            <li v-for="(reason, index) in view.latestProductionShortage.reasons" :key="`${reason.tag}-${index}`">
              <span class="reason">{{ reason.label }}</span>
              <span v-if="reason.resourceId !== null" class="muted"> · Resource {{ reason.resourceId }}</span>
              <span
                v-for="entry in reason.quantities"
                :key="entry.field"
                class="mono muted"
              > · {{ labelCase(entry.field) }} {{ quantityText(entry.value, scale) }}</span>
            </li>
          </ul>
          <p v-else class="unknown-note">{{ shortageReasons(view.latestProductionShortage) }}</p>
        </template>
        <p v-else class="unknown-note">{{ shortageReasons(null) }}</p>
      </article>

      <article aria-labelledby="activity-maintenance-heading">
        <h4 id="activity-maintenance-heading">Last recorded maintenance block (event window)</h4>
        <template v-if="view.latestMaintenanceShortage">
          <p class="mono">
            Maintenance · {{ view.latestMaintenanceShortage.scheduleId ?? 'schedule unknown' }}
            · last block tick {{ view.latestMaintenanceShortage.tick ?? 'unknown' }}
            · age {{ view.latestMaintenanceShortage.ageTicks ?? 'unknown' }} tick(s)
            ({{ view.latestMaintenanceShortage.stale === null ? 'staleness unknown' :
              view.latestMaintenanceShortage.stale ? 'stale' : 'same tick as snapshot' }})
          </p>
          <p v-if="view.latestMaintenanceShortage.laterOutcome" class="recovered">
            Later {{ view.latestMaintenanceShortage.laterOutcome.kind }} recorded at tick
            {{ view.latestMaintenanceShortage.laterOutcome.tick ?? 'unknown' }} for this schedule;
            the block is not necessarily current.
          </p>
          <ul v-if="view.latestMaintenanceShortage.reasons.length > 0" class="reasons" role="list">
            <li v-for="(reason, index) in view.latestMaintenanceShortage.reasons" :key="`${reason.tag}-${index}`">
              <span class="reason">{{ reason.label }}</span>
              <span v-if="reason.resourceId !== null" class="muted"> · Resource {{ reason.resourceId }}</span>
              <span
                v-for="entry in reason.quantities"
                :key="entry.field"
                class="mono muted"
              > · {{ labelCase(entry.field) }} {{ quantityText(entry.value, scale) }}</span>
            </li>
          </ul>
          <p v-else class="unknown-note">{{ shortageReasons(view.latestMaintenanceShortage) }}</p>
        </template>
        <p v-else class="unknown-note">{{ shortageReasons(null) }}</p>
      </article>
    </section>

    <section class="group" aria-labelledby="activity-contracts-heading">
      <h3 id="activity-contracts-heading">Remote contracts · host dispatch</h3>
      <p class="hint">
        Stage 1 keeps existing remote supply host-dispatched. The browser never sends a period or infers
        a shipment; an undispatched outstanding period is labelled honestly until Stage 2.
      </p>
      <p v-if="!view.remoteContractsKnown" class="unknown-note">
        Contracts were not exported, so remote dispatch state is unknown.
      </p>
      <ul v-else-if="view.remoteContracts.length > 0" class="contracts" role="list">
        <li
          v-for="contract in view.remoteContracts"
          :key="contract.id"
          class="contract"
          :data-dispatch="contract.dispatch"
        >
          <p>
            <strong>Contract {{ contract.id }}</strong>
            <span class="tag">{{ labelCase(contract.status) }}</span>
            <span v-if="contract.outstanding" class="tag" data-flag="outstanding">Outstanding</span>
          </p>
          <p class="muted">{{ contract.customerLabel }} ← {{ contract.providerLabel }}</p>
          <p class="mono">
            {{ contract.resourceLabel }} · {{ quantityText(contract.quantityPerPeriod, scale) }} per period
            · wage {{ quantityText(contract.wagePerPeriod, scale) }}
            · next period {{ contract.nextPeriod ?? 'unknown' }}
            · arrears {{ contract.arrearsPeriods ?? 'unknown' }}
          </p>
          <p class="mono">
            Route {{ contract.route.join(' → ') }} ({{ contract.routeLocationLabels.join(' → ') }})
          </p>
          <p class="dispatch">{{ contract.dispatchLabel }}</p>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No remote contracts recorded in this snapshot. Absence means unknown, not zero.
      </p>
    </section>
  </section>
</template>

<style scoped>
.panel { display: grid; gap: 1rem; }
.panel__head, .group { display: grid; gap: 0.7rem; }
.group { border-top: 1px solid var(--line); padding-top: 0.8rem; }
.hint { margin: 0; color: var(--ink-muted, #8fa3b8); font-size: 0.85rem; }
.unknown-note { padding: 0.6rem; border: 1px dashed var(--amber-400); color: var(--amber-300); }
.empty { color: var(--ink-muted, #8fa3b8); }
.inline-list { display: flex; flex-wrap: wrap; gap: 0.4rem 1rem; padding: 0; list-style: none; }
.pager { display: flex; gap: 0.6rem; flex-wrap: wrap; }
.people, .contracts { display: grid; gap: 0.8rem; padding: 0; list-style: none; }
.person, .contract {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  padding: 0.8rem;
  display: grid;
  gap: 0.5rem;
}
.person__head { display: flex; flex-wrap: wrap; gap: 0.5rem; align-items: center; }
.tag {
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  padding: 0 0.35rem;
  font-size: 0.8rem;
}
.tag[data-flag='busy'] { color: var(--teal-300); }
.tag[data-flag='unavailable'], .tag[data-flag='outstanding'] { color: var(--amber-300); }
.activity { margin: 0; }
.needs { display: grid; grid-template-columns: repeat(auto-fit, minmax(9rem, 1fr)); gap: 0.35rem 1rem; margin: 0; }
.needs div { display: flex; justify-content: space-between; gap: 0.5rem; border-bottom: 1px dotted var(--line); }
.needs dt { color: var(--ink-muted, #8fa3b8); }
.needs dd { margin: 0; }
.completed { margin: 0; }
.decision { display: grid; gap: 0.35rem; }
.decision p { margin: 0; }
.reasons { display: grid; gap: 0.25rem; padding-left: 1.1rem; margin: 0; }
.reason { color: var(--amber-300); }
.recovered { color: var(--teal-300); }
.contracts .contract { gap: 0.35rem; }
.contract p { margin: 0; }
.dispatch { color: var(--amber-300); font-weight: 600; }
.mono { font-family: var(--mono); }
.muted { color: var(--ink-muted, #8fa3b8); }
</style>
