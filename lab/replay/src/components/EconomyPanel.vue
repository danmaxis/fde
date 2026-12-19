<script setup lang="ts">
/**
 * Read-only "Economy" view.
 *
 * Accounts, stock buckets, the ledger, production capacity, contracts, holds,
 * shipments and contract events are projections of an already recorded World
 * and event window. The panel never decides a domain outcome and never infers a
 * stock: reserved/in-transit/inaccessible buckets stay separate, a recorded zero
 * is shown as a known zero, an absent field is unknown, and declared recipe
 * capacity is never turned into stock or added to journal usage.
 *
 * Causal links reuse `resolveCausalParent` over the complete supplied event
 * window, exactly like ScheduledWorkPanel and InstitutionsPanel; a selected
 * parent is published through the same `select-event` flow.
 */
import { computed, ref } from 'vue'

import { labelCase, quantityText } from '../format'
import { cursorGroupEmptyText, filterAtCursor, hiddenUnknownText, isAtCursor } from '../model/tickCursor'
import CursorTick from './CursorTick.vue'
import {
  accountPage,
  ledgerPage,
  readEconomy,
  type ContractEventView,
  type EconomyAccountGroup,
  type EconomyAccountView,
  type EconomyBucketView,
  type LedgerMovementKind,
  type RecipeCapacityView,
} from '../model/economy'
import {
  resolveCausalParent,
  type CausalParentResolution,
  type ContractView,
  type ScheduledWorkEventView,
  type ShipmentView,
} from '../model/projections'
import type { ReplayLabels } from '../model/replay'

const props = withDefaults(
  defineProps<{
    /** Serialized World (replay frame or live snapshot); may be unreadable. */
    world: unknown
    /** Scale declared by the export (replay) or the canonical live scale. */
    quantityScale: number
    /** Runtime-recorded event window; the replay export carries none. */
    events?: readonly unknown[]
    /** Shared presentation-only tick cursor; null means no tick is selected. */
    cursorTick?: number | null
    /** "Only records at cursor": filter tick-stamped rows before pagination. */
    onlyAtCursor?: boolean
    /** The returned-window boundary notice, when the cursor predates the window. */
    cursorNotice?: string | null
    labels?: ReplayLabels
  }>(),
  {
    events: () => [],
    cursorTick: null,
    onlyAtCursor: false,
    labels: () => ({ accounts: {}, resources: {}, people: {}, organizations: {} }),
  },
)

const emit = defineEmits<{
  (event: 'select-event', selected: ScheduledWorkEventView): void
  (event: 'select-tick', tick: number | null): void
}>()

const view = computed(() => readEconomy(props.world, props.labels, props.events))
const scale = computed(() => props.quantityScale)

/** True only when the record's tick is recorded and equals the shared cursor. */
function atCursor(tick: number | null): boolean {
  return isAtCursor(tick, props.cursorTick)
}

/**
 * The cursor the panels filter on: null unless the shared switch is on, so a
 * cleared cursor can never leave a filter half-applied.
 */
const filterCursor = computed(() => (props.onlyAtCursor ? props.cursorTick : null))

/**
 * Tick-stamped lists are filtered *before* they are paged, so page one is the
 * first page of the rows recorded at the cursor. Current-state fields (accounts,
 * stock buckets, capacities) carry no tick and stay at the latest snapshot.
 */
function ledgerFilter(account: EconomyAccountView) {
  return filterAtCursor(account.ledger, (row) => row.tick, filterCursor.value)
}

function usageFilter(recipe: RecipeCapacityView) {
  return filterAtCursor(recipe.usage, (usage) => usage.tick, filterCursor.value)
}

const contractEventsFilter = computed(() =>
  filterAtCursor(view.value.contractEvents, (event) => event.tick, filterCursor.value))

const filterActive = computed(() => filterCursor.value !== null)

/** One visible sentence for the whole panel, so the count is never per-list noise. */
const hiddenUnknown = computed(() => {
  if (!filterActive.value) return 0
  let total = 0
  for (const group of view.value.groups) {
    for (const account of group.accounts) total += ledgerFilter(account).hiddenUnknown
  }
  for (const recipe of view.value.recipes) total += usageFilter(recipe).hiddenUnknown
  total += contractEventsFilter.value.hiddenUnknown
  return total
})

/** Presentation windows only: every recorded account and ledger row stays reachable. */
const ACCOUNT_PAGE_SIZE = 25
const LEDGER_PAGE_SIZE = 20
const accountPages = ref<Record<string, number>>({})
const ledgerPages = ref<Record<string, number>>({})

const affiliationLabel: Record<EconomyAccountView['affiliation'], string> = {
  affiliated: 'Affiliated',
  independent: 'Independent',
  unknown: 'Affiliation unknown',
}

const movementLabel: Record<LedgerMovementKind, string> = {
  source: 'Source',
  sink: 'Sink',
  transfer: 'Transfer',
  bucket: 'Bucket movement',
  unknown: 'Movement unknown',
}

const contractStatusLabel: Record<ContractView['status'], string> = {
  active: 'Active',
  suspended: 'Suspended',
  failed: 'Failed',
  cancelled: 'Cancelled',
  inactive: 'Inactive',
  unknown: 'Unknown',
}

const shipmentStatusLabel: Record<ShipmentView['status'], string> = {
  in_transit: 'In transit',
  blocked: 'Blocked',
  delivered: 'Delivered',
  lost: 'Lost',
  diverted: 'Diverted',
  cancelled: 'Cancelled',
  unknown: 'Unknown status',
}

const bucketLabels: Readonly<Record<string, string>> = {
  available: 'Available',
  reserved: 'Reserved',
  in_transit: 'In transit',
  inaccessible: 'Inaccessible',
}

function bucketText(bucket: EconomyBucketView): string {
  return bucketLabels[bucket.name] ?? labelCase(bucket.name)
}

function triText(value: boolean | null): string {
  return value === null ? 'unknown' : value ? 'yes' : 'no'
}

function ownerText(account: EconomyAccountView): string {
  if (account.ownerKind === 'person') return `Person · ${account.ownerLabel}`
  if (account.ownerKind === 'organization') return `Organization · ${account.ownerLabel}`
  // The recorded kind stays verbatim; it is never forced into a known owner kind.
  return account.ownerLabel
}

function accountPageFor(group: EconomyAccountGroup) {
  return accountPage(group, accountPages.value[group.key] ?? 0, ACCOUNT_PAGE_SIZE)
}

function moveAccountPage(group: EconomyAccountGroup, delta: number): void {
  const current = accountPageFor(group)
  const next = Math.min(Math.max(current.page + delta, 0), current.pages - 1)
  accountPages.value = { ...accountPages.value, [group.key]: next }
}

function ledgerPageFor(account: EconomyAccountView) {
  const filter = ledgerFilter(account)
  const paged = ledgerPage({ ...account, ledger: filter.rows },
    ledgerPages.value[String(account.id)] ?? 0, LEDGER_PAGE_SIZE)
  return { ...paged, filter }
}

function movePage(account: EconomyAccountView, delta: number): void {
  const current = ledgerPageFor(account)
  const next = Math.min(Math.max(current.page + delta, 0), current.pages - 1)
  ledgerPages.value = { ...ledgerPages.value, [String(account.id)]: next }
}

function contractEventLabel(event: ContractEventView): string {
  const contract = event.contractId === null ? 'contract unknown' : `Contract ${event.contractId}`
  const period = event.period === null ? 'period unknown' : `period ${event.period}`
  return `${contract} · ${labelCase(event.kind)} · ${period}`
}

function recipeTitle(recipe: RecipeCapacityView): string {
  return `Recipe ${recipe.id}`
}

/**
 * A causal parent that exists in the supplied event window but is not listed in
 * this panel (the panel lists no events of its own). It stays selectable and is
 * published through the same `select-event` flow.
 */
const externalSelection = ref<ScheduledWorkEventView | null>(null)

/**
 * Resolve every `caused_by` id recorded on a ledger row or contract event
 * against the complete supplied event set, not only the rows this panel lists.
 */
const causalIndex = computed<ReadonlyMap<number, CausalParentResolution>>(() => {
  const map = new Map<number, CausalParentResolution>()
  const resolve = (id: number): void => {
    if (!map.has(id)) map.set(id, resolveCausalParent(props.events, id))
  }
  for (const group of view.value.groups) {
    for (const account of group.accounts) {
      for (const row of account.ledger) for (const id of row.causalEventIds) resolve(id)
    }
  }
  for (const event of view.value.contractEvents) {
    for (const id of event.causalEventIds) resolve(id)
  }
  return map
})

function parentOf(id: number): CausalParentResolution | undefined {
  return causalIndex.value.get(id)
}

function isSelectableParent(id: number): boolean {
  const parent = parentOf(id)
  return parent !== undefined && parent.status !== 'missing'
}

/** Follow a recorded causal link; a missing parent is never a live button. */
function followCausalParent(id: number): void {
  const parent = parentOf(id)
  if (parent === undefined || parent.status === 'missing') return
  externalSelection.value = parent.event
  emit('select-event', parent.event)
}
</script>

<template>
  <section class="panel" aria-labelledby="economy-heading">
    <div class="panel__head">
      <h2 id="economy-heading">Economy</h2>
      <p class="hint">
        Accounts, stock buckets, ledger, production capacity, contracts and logistics exactly as
        recorded. Read-only: reserved stock is never shown as available, a capacity is never turned
        into stock, and an absent field is unknown rather than zero.
      </p>
    </div>

    <p v-for="note in view.notes" :key="note" class="unknown-note" role="status">{{ note }}</p>

    <p v-if="filterActive" class="filter-note" role="status">
      <template v-if="cursorNotice">
        {{ cursorNotice }}. This filter can only show records the returned window still carries.
      </template>
      <template v-else>Showing records recorded at tick {{ cursorTick }}.</template>
      {{ hiddenUnknownText(hiddenUnknown) }}.
    </p>

    <div class="group" aria-labelledby="economy-accounts-heading">
      <h3 id="economy-accounts-heading">Accounts · owner, location and stock buckets</h3>
      <p class="hint">
        Grouped by faction through the institutions projection; an unrecorded membership is unknown,
        not independent.
      </p>
      <p v-if="!view.accountsKnown" class="unknown-note" role="status">
        Accounts not recorded in this snapshot (unknown, not empty).
      </p>
      <div v-for="group in view.groups" :key="group.key" class="subgroup">
        <h4>
          <span>{{ group.label }}</span>
          <span
            v-if="group.kind === 'faction' && !group.recordedInInstitutions"
            class="flag flag--warn"
          >
            organization not recorded in institutions
          </span>
        </h4>
        <p class="row__line muted">
          {{ accountPageFor(group).total }} accounts · page
          {{ accountPageFor(group).page + 1 }} / {{ accountPageFor(group).pages }}
        </p>
        <div v-if="accountPageFor(group).pages > 1" class="pager">
          <button
            type="button"
            :disabled="accountPageFor(group).page === 0"
            @click="moveAccountPage(group, -1)"
          >
            Previous accounts
          </button>
          <button
            type="button"
            :disabled="accountPageFor(group).page + 1 === accountPageFor(group).pages"
            @click="moveAccountPage(group, 1)"
          >
            Next accounts
          </button>
        </div>
        <ul class="rows" role="list">
          <li
            v-for="account in accountPageFor(group).accounts"
            :key="`account-${account.id}`"
            class="row"
            :data-account="account.id"
          >
            <p class="row__title">
              <span>{{ account.label }}</span>
              <span class="mono muted">#{{ account.id }}</span>
              <span class="flag" :data-affiliation="account.affiliation">
                {{ affiliationLabel[account.affiliation] }}
              </span>
            </p>

            <dl class="facts">
              <div>
                <dt>Owner</dt>
                <dd>{{ ownerText(account) }}</dd>
              </div>
              <div>
                <dt>Location</dt>
                <dd class="mono">
                  {{ account.location === null ? 'location not recorded' : `location ${account.location}` }}
                </dd>
              </div>
              <div>
                <dt>Faction</dt>
                <dd>{{ account.organizationLabel ?? 'none recorded' }}</dd>
              </div>
            </dl>

            <div class="block">
              <h5>Stock buckets</h5>
              <ul v-if="account.resources.length > 0" class="resources" role="list">
                <li
                  v-for="resource in account.resources"
                  :key="`account-${account.id}-resource-${resource.resourceId}`"
                  class="resource"
                >
                  <p class="resource__name">
                    <span>{{ resource.resourceLabel }}</span>
                    <span class="mono muted">#{{ resource.resourceId }}</span>
                  </p>
                  <ul class="buckets" role="list">
                    <li
                      v-for="bucket in resource.buckets"
                      :key="bucket.name"
                      :data-bucket="bucket.name"
                      :data-state="bucket.state"
                    >
                      <span class="bucket__name">{{ bucketText(bucket) }}</span>
                      <span class="mono">{{ quantityText(bucket.value, scale) }}</span>
                      <span v-if="bucket.zero" class="flag flag--ok">known zero</span>
                      <span v-else-if="bucket.state === 'unknown'" class="flag">
                        absent · unknown, not zero
                      </span>
                      <span v-else-if="bucket.state === 'invalid'" class="flag flag--warn">
                        unreadable quantity
                      </span>
                      <span v-if="!bucket.canonical" class="flag">extra recorded bucket</span>
                    </li>
                  </ul>
                  <p class="row__line mono muted">
                    recorded total {{ quantityText(resource.total, scale) }}
                  </p>
                  <p v-if="!resource.balanceKnown" class="unknown-note">
                    Balance not recorded for this resource (unknown, not zero).
                  </p>
                </li>
              </ul>
              <p v-else-if="account.balancesKnown" class="row__line muted">
                No resource balance recorded on this account (none recorded).
              </p>
              <p v-else class="unknown-note">
                Account balances not recorded (unknown, not zero).
              </p>
            </div>

            <div class="block">
              <h5>Ledger · most recent first</h5>
              <p v-if="!account.ledgerKnown" class="unknown-note">
                Ledger not recorded in this snapshot (unknown, not zero).
              </p>
              <p v-else-if="account.ledger.length === 0" class="row__line muted">
                No ledger entry recorded for this account (none recorded).
              </p>
              <template v-else>
                <template v-if="ledgerPageFor(account).rows.length > 0">
                <p class="row__line muted">
                  {{ ledgerPageFor(account).total }} recorded entries · page
                  {{ ledgerPageFor(account).page + 1 }} / {{ ledgerPageFor(account).pages }}
                </p>
                <div class="pager">
                  <button
                    type="button"
                    :disabled="ledgerPageFor(account).page === 0"
                    @click="movePage(account, -1)"
                  >
                    Previous page
                  </button>
                  <button
                    type="button"
                    :disabled="ledgerPageFor(account).page + 1 === ledgerPageFor(account).pages"
                    @click="movePage(account, 1)"
                  >
                    Next page
                  </button>
                </div>
                </template>
                <p v-if="ledgerPageFor(account).rows.length === 0"
                  :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
                  {{ cursorGroupEmptyText('ledger entry', cursorTick, cursorNotice) }}
                  {{ account.ledger.length }} recorded in total.
                </p>
                <ul v-else class="ledger" role="list">
                  <li
                    v-for="row in ledgerPageFor(account).rows"
                    :key="`ledger-${row.id}`"
                    class="ledger__item"
                    :data-ledger-row="row.id"
                    :data-cursor="atCursor(row.tick)"
                  >
                    <p class="row__title">
                      <CursorTick :tick="row.tick" :cursor-tick="cursorTick"
                        @select-tick="emit('select-tick', $event)" />
                      <span class="mono">#{{ row.id }}</span>
                      <span class="flag" :data-movement="row.movementKind">
                        {{ movementLabel[row.movementKind] }}
                      </span>
                      <span class="mono">{{ row.operation }}</span>
                    </p>
                    <p class="row__line">
                      <span>{{ row.cause }}</span>
                      <span class="muted"> · </span>
                      <span class="mono">
                        {{ quantityText(row.quantity, scale) }} {{ row.resourceLabel }}
                      </span>
                    </p>
                    <p class="row__line mono muted">{{ row.fromLabel }} → {{ row.toLabel }}</p>
                    <p class="causal">
                      <span class="causal__label">Caused by</span>
                      <template v-if="row.causalEventIds.length > 0">
                        <template v-for="causeId in row.causalEventIds" :key="`ledger-${row.id}-${causeId}`">
                          <button
                            v-if="isSelectableParent(causeId)"
                            type="button"
                            class="causal__link mono"
                            :data-causal-status="parentOf(causeId)?.status"
                            @click="followCausalParent(causeId)"
                          >
                            event {{ causeId }}
                          </button>
                          <span
                            v-else
                            class="causal__missing mono"
                            :data-causal-status="parentOf(causeId)?.status ?? 'missing'"
                          >
                            event {{ causeId }} · not in the supplied event window
                          </span>
                        </template>
                      </template>
                      <span v-else class="muted">
                        No causal event recorded in the supplied window for this entry.
                      </span>
                    </p>
                  </li>
                </ul>
              </template>
            </div>
          </li>
        </ul>
      </div>
    </div>

    <div class="group" aria-labelledby="economy-production-heading">
      <h3 id="economy-production-heading">Production capacity</h3>
      <p class="hint">
        Declared recipe limits read from the catalogue. Usage comes from the production journal and
        is shown per tick, separately: neither is stock, and native production is never counted
        twice.
      </p>
      <p v-if="!view.recipesKnown" class="unknown-note" role="status">
        Recipe catalogue not recorded (unknown, not zero).
      </p>
      <p v-else-if="view.recipes.length === 0" class="row__line muted">
        No recipe is recorded in this snapshot (none recorded).
      </p>
      <ul v-else class="rows" role="list">
        <li v-for="recipe in view.recipes" :key="`recipe-${recipe.id}`" class="row">
          <p class="row__title">
            <span>{{ recipeTitle(recipe) }}</span>
            <span class="mono muted">{{ recipe.source ?? 'source not recorded' }}</span>
            <span class="flag">authority {{ recipe.authority ?? 'unknown' }}</span>
          </p>

          <dl class="facts">
            <div>
              <dt>Output</dt>
              <dd>{{ recipe.outputLabel }}</dd>
            </div>
            <div>
              <dt>Output capacity</dt>
              <dd class="mono">{{ quantityText(recipe.outputCapacity, scale) }}</dd>
            </div>
            <div>
              <dt>Labour capacity</dt>
              <dd class="mono">{{ quantityText(recipe.laborCapacity, scale) }}</dd>
            </div>
            <div>
              <dt>Access required</dt>
              <dd class="mono">{{ triText(recipe.accessRequired) }}</dd>
            </div>
            <div>
              <dt>Maintained</dt>
              <dd class="mono">{{ triText(recipe.maintained) }}</dd>
            </div>
          </dl>

          <div class="block">
            <h5>Declared inputs at the output capacity</h5>
            <ul v-if="recipe.inputs.length > 0" class="assignments" role="list">
              <li
                v-for="(input, index) in recipe.inputs"
                :key="`recipe-${recipe.id}-input-${index}`"
              >
                <span class="assign__role">Input {{ index + 1 }}</span>
                <span>{{ input.resourceLabel }}</span>
                <span class="mono muted">{{ quantityText(input.quantity, scale) }}</span>
              </li>
            </ul>
            <p v-else class="row__line muted">No declared input recorded (none recorded).</p>
            <p class="row__line muted">
              Inputs are recorded against the declared output capacity; a recorded plan consumes
              proportionally and this view never recomputes that arithmetic.
            </p>
          </div>

          <div class="block">
            <h5>Recorded per-tick usage</h5>
            <p v-if="!recipe.usageKnown" class="unknown-note">
              This snapshot records no production journal; usage is unknown, not zero.
            </p>
            <p v-else-if="recipe.usage.length === 0" class="row__line muted">
              No production receipt recorded for this recipe (none recorded).
            </p>
            <p v-else-if="filterActive && usageFilter(recipe).rows.length === 0"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('recorded usage', cursorTick, cursorNotice) }}
              {{ recipe.usage.length }} recorded in total.
            </p>
            <ul v-else class="assignments" role="list">
              <li
                v-for="usage in usageFilter(recipe).rows"
                :key="`recipe-${recipe.id}-tick-${usage.tick ?? 'unknown'}`"
                :data-cursor="atCursor(usage.tick)"
              >
                <CursorTick :tick="usage.tick" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" />
                <span class="muted">{{ usage.receipts }} receipt(s)</span>
                <span class="mono">planned {{ quantityText(usage.planned, scale) }}</span>
                <span class="mono">completed {{ quantityText(usage.completed, scale) }}</span>
                <span class="mono muted">labour {{ quantityText(usage.labor, scale) }}</span>
              </li>
            </ul>
          </div>
        </li>
      </ul>
    </div>

    <div class="group" aria-labelledby="economy-contracts-heading">
      <h3 id="economy-contracts-heading">Contracts · holds, period and failure</h3>
      <p class="hint">
        Holds come from the serialized reservations: a hold whose reservation is not exported is not
        standing, and an absent reservations map is unknown, not released.
      </p>
      <p v-if="!view.contractsKnown" class="unknown-note" role="status">
        Contracts not recorded in this snapshot (unknown, not empty).
      </p>
      <p v-else-if="view.contracts.length === 0" class="row__line muted">
        No contract is recorded in this snapshot (none recorded).
      </p>
      <ul v-else class="rows" role="list">
        <li v-for="contract in view.contracts" :key="`contract-${contract.id}`" class="row">
          <p class="row__title">
            <span>Contract {{ contract.id }}</span>
            <span class="row__status" :data-status="contract.status">
              {{ contractStatusLabel[contract.status] }}
            </span>
          </p>
          <p v-if="contract.failureCause !== null" class="failure">
            Failure cause: <span class="mono">{{ contract.failureCause }}</span>
          </p>

          <dl class="facts">
            <div>
              <dt>Next period</dt>
              <dd class="mono">{{ contract.nextPeriod ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Last paid period</dt>
              <dd class="mono">{{ contract.lastPaidPeriod ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Arrears (periods)</dt>
              <dd class="mono">{{ contract.arrearsPeriods ?? 'not recorded' }}</dd>
            </div>
            <div v-if="contract.shortfalls.length > 0">
              <dt>Fell short</dt>
              <dd>
                {{ contract.shortfalls.map((row) => `${row.periods} ${row.periods === 1 ? 'period' : 'periods'}: ${row.side === 'both' ? 'both sides' : `the ${row.side}`} (${row.cause.replace('_', ' ')})`).join('; ') }}
              </dd>
            </div>
            <div v-if="contract.late !== null">
              <dt>Debts when it ends</dt>
              <dd>
                due {{ contract.late.dueAfterTicks }} ticks later<span v-if="contract.late.ratePpm > 0">, {{ contract.late.ratePpm / 10_000 }}% per {{ contract.late.interestPeriodTicks }} ticks late{{ contract.late.compound ? ', compound' : '' }}</span><span v-if="contract.late.lateFee > 0">, fee after {{ contract.late.graceTicks }} ticks of grace</span>
              </dd>
            </div>
            <div>
              <dt>Period length</dt>
              <dd class="mono">{{ contract.periodTicks ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Resource</dt>
              <dd>{{ contract.resourceLabel }}</dd>
            </div>
            <div>
              <dt>Quantity / period</dt>
              <dd class="mono">{{ quantityText(contract.quantityPerPeriod, scale) }}</dd>
            </div>
            <div>
              <dt>Wage / period</dt>
              <dd class="mono">{{ quantityText(contract.wagePerPeriod, scale) }}</dd>
            </div>
            <div>
              <dt>Customer</dt>
              <dd>{{ contract.customerLabel }}</dd>
            </div>
            <div>
              <dt>Provider</dt>
              <dd>{{ contract.providerLabel }}</dd>
            </div>
          </dl>

          <div class="block">
            <h5>Holds currently standing</h5>
            <p v-if="!contract.holdsKnown" class="unknown-note">
              This snapshot records no reservations map; standing holds are unknown, not released.
            </p>
            <ul v-else class="assignments" role="list">
              <li
                v-for="hold in contract.holds"
                :key="`contract-${contract.id}-hold-${hold.purpose}`"
                :data-hold="hold.purpose"
                :data-standing="hold.standing === null ? 'unknown' : hold.standing ? 'true' : 'false'"
              >
                <span class="assign__role">{{ labelCase(hold.purpose) }}</span>
                <template v-if="hold.reservationId === null">
                  <span class="muted">no hold recorded</span>
                </template>
                <template v-else>
                  <span class="mono">reservation #{{ hold.reservationId }}</span>
                  <span v-if="hold.standing === true" class="flag flag--ok">standing</span>
                  <span v-else-if="hold.standing === false" class="flag flag--warn">
                    not standing · no reservation exported
                  </span>
                  <span v-else class="flag">standing: unknown</span>
                  <span v-if="hold.purposeText !== null" class="mono muted">
                    {{ hold.purposeText }}
                  </span>
                  <span class="mono muted">
                    {{ hold.resourceLabel ?? 'resource unknown' }}
                    {{ quantityText(hold.quantity, scale) }}
                  </span>
                </template>
              </li>
            </ul>
          </div>
        </li>
      </ul>
    </div>

    <div class="group" aria-labelledby="economy-logistics-heading">
      <h3 id="economy-logistics-heading">Logistics · shipments</h3>
      <p v-if="!view.shipmentsKnown" class="unknown-note" role="status">
        Logistics not recorded in this snapshot (unknown, not none).
      </p>
      <p v-else-if="view.shipments.length === 0" class="row__line muted">
        No shipment is recorded in this snapshot (none recorded).
      </p>
      <ul v-else class="rows" role="list">
        <li v-for="shipment in view.shipments" :key="`shipment-${shipment.id}`" class="row">
          <p class="row__title">
            <span>Shipment {{ shipment.id }}</span>
            <span class="row__status" :data-status="shipment.status">
              {{ shipmentStatusLabel[shipment.status] }}
            </span>
          </p>
          <dl class="facts">
            <div>
              <dt>From</dt>
              <dd>{{ shipment.fromLabel }}</dd>
            </div>
            <div>
              <dt>To</dt>
              <dd>{{ shipment.toLabel }}</dd>
            </div>
            <div>
              <dt>Resource</dt>
              <dd>{{ shipment.resourceLabel }}</dd>
            </div>
            <div>
              <dt>Quantity</dt>
              <dd class="mono">{{ quantityText(shipment.quantity, scale) }}</dd>
            </div>
            <div>
              <dt>Route</dt>
              <dd class="mono">
                {{ shipment.route === null ? 'route not recorded' : `route ${shipment.route.join(' → ')}` }}
              </dd>
            </div>
            <div>
              <dt>Dispatched</dt>
              <dd class="mono">
                {{
                  shipment.dispatchedAt === null
                    ? 'dispatch not recorded'
                    : `dispatched tick ${shipment.dispatchedAt}`
                }}
              </dd>
            </div>
            <div>
              <dt>Arrival</dt>
              <dd class="mono">
                {{ shipment.arrivalAt === null ? 'arrival not recorded' : `arrival tick ${shipment.arrivalAt}` }}
              </dd>
            </div>
            <div>
              <dt>Route risk</dt>
              <dd class="mono">{{ shipment.routeRisk ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Maximum accepted risk</dt>
              <dd class="mono">{{ shipment.maximumAcceptedRisk ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Route capacity</dt>
              <dd class="mono">{{ quantityText(shipment.routeCapacity, scale) }}</dd>
            </div>
            <div>
              <dt>Contract</dt>
              <dd class="mono">
                {{ shipment.contractId === null ? 'none recorded' : `#${shipment.contractId}` }}
              </dd>
            </div>
          </dl>
          <p v-if="shipment.status === 'unknown'" class="unknown-note">
            Recorded status “{{ shipment.rawStatus }}” is not a recognised shipment state.
          </p>
        </li>
      </ul>
    </div>

    <div class="group" aria-labelledby="economy-contract-events-heading">
      <h3 id="economy-contract-events-heading">Contract events</h3>
      <p class="hint">
        The recorded contract lifecycle. Select a causal event to inspect it in the existing
        causal/inspector flow; causes are resolved against the complete supplied event window.
      </p>
      <p v-if="!view.contractEventsKnown" class="unknown-note" role="status">
        Contract events not recorded in this snapshot (unknown, not empty).
      </p>
      <p v-else-if="view.contractEvents.length === 0" class="row__line muted">
        No contract event is recorded in this snapshot (none recorded).
      </p>
      <p v-else-if="filterActive && contractEventsFilter.rows.length === 0"
        :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
        {{ cursorGroupEmptyText('contract event', cursorTick, cursorNotice) }}
        {{ view.contractEvents.length }} recorded in total.
      </p>
      <ul v-else class="rows" role="list">
        <li
          v-for="contractEvent in contractEventsFilter.rows"
          :key="`contract-event-${contractEvent.index}`"
          class="row"
          :data-contract-event="contractEvent.index"
          :data-cursor="atCursor(contractEvent.tick)"
        >
          <p class="row__title">
            <CursorTick :tick="contractEvent.tick" :cursor-tick="cursorTick"
              @select-tick="emit('select-tick', $event)" />
            <span>{{ contractEventLabel(contractEvent) }}</span>
            <span v-if="!contractEvent.kindKnown" class="flag flag--warn">unrecognised kind</span>
          </p>
          <p class="row__line mono muted">
            cause {{ contractEvent.cause ?? 'not recorded' }}
          </p>
          <p class="causal">
            <span class="causal__label">Caused by</span>
            <template v-if="contractEvent.causalEventIds.length > 0">
              <template
                v-for="causeId in contractEvent.causalEventIds"
                :key="`contract-event-${contractEvent.index}-${causeId}`"
              >
                <button
                  v-if="isSelectableParent(causeId)"
                  type="button"
                  class="causal__link mono"
                  :data-causal-status="parentOf(causeId)?.status"
                  @click="followCausalParent(causeId)"
                >
                  event {{ causeId }}
                </button>
                <span
                  v-else
                  class="causal__missing mono"
                  :data-causal-status="parentOf(causeId)?.status ?? 'missing'"
                >
                  event {{ causeId }} · not in the supplied event window
                </span>
              </template>
            </template>
            <span v-else class="muted">
              No causal event recorded in the supplied window.
            </span>
          </p>
        </li>
      </ul>

      <div v-if="externalSelection" class="json-block external" role="status">
        <p class="row__title">
          <span class="mono muted">tick {{ externalSelection.tick ?? '—' }}</span>
          <span>{{ labelCase(externalSelection.rawKind) }}</span>
          <span class="flag">causal parent</span>
        </p>
        <p class="hint">
          Event {{ externalSelection.id ?? '—' }} is recorded under
          <span class="mono">{{ externalSelection.ruleId }}</span>. It is shown as recorded; no
          outcome is inferred from it.
        </p>
        <pre class="json mono">{{ JSON.stringify(externalSelection.raw, null, 2) }}</pre>
      </div>
    </div>
  </section>
</template>

<style scoped>
.panel {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 0.8rem 0.9rem;
  background: var(--surface-panel);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  min-width: 0;
}

.panel__head {
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
}

.group,
.block,
.subgroup {
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
}

.group {
  border-top: 1px solid var(--line-soft);
  padding-top: 0.55rem;
}

h2 {
  font-size: 0.76rem;
  letter-spacing: 0.15em;
  text-transform: uppercase;
  color: var(--teal-300);
}

h3 {
  font-size: 0.7rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

h4 {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.4rem;
  font-size: 0.7rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ink-soft);
}

h5 {
  font-size: 0.65rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.hint,
.muted {
  font-size: 0.73rem;
  color: var(--ink-muted);
}

.rows,
.resources,
.buckets,
.assignments,
.ledger {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
}

.row,
.resource,
.ledger__item {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  padding: 0.45rem 0.55rem;
  background: var(--surface-sunken);
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
}

.resource,
.ledger__item {
  background: var(--surface-inset);
}

/* A row recorded at the shared cursor: outline plus the visible "at cursor"
   text inside CursorTick, never colour alone. */
.row[data-cursor='true'],
.ledger__item[data-cursor='true'],
.assignments li[data-cursor='true'] {
  outline: 1px solid var(--teal-400);
  outline-offset: 2px;
}

.resource__name {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem;
  font-size: 0.8rem;
  font-weight: 600;
  color: var(--ink);
  margin: 0;
}

.bucket__name {
  min-width: 6.5rem;
}

.buckets li,
.assignments li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.76rem;
  color: var(--ink-soft);
}

.assign__role {
  font-size: 0.64rem;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--ink-muted);
  min-width: 3.6rem;
}

.row__title {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.4rem;
  font-size: 0.84rem;
  font-weight: 600;
  color: var(--ink);
  margin: 0;
}

.row__line {
  font-size: 0.74rem;
  color: var(--ink-soft);
  overflow-wrap: anywhere;
  margin: 0;
}

.row__status,
.flag {
  font-size: 0.63rem;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  padding: 0.03rem 0.32rem;
  border-radius: 999px;
  border: 1px solid var(--line);
  color: var(--ink-muted);
  font-weight: 600;
}

.row__status[data-status='active'],
.flag--ok {
  color: var(--ok-400);
  border-color: var(--ok-400);
}

.row__status[data-status='suspended'],
.flag--warn {
  color: var(--amber-300);
  border-color: var(--amber-400);
}

.row__status[data-status='failed'],
.row__status[data-status='cancelled'] {
  color: var(--danger-300);
  border-color: var(--danger-500);
}

.flag[data-affiliation='unknown'],
.flag[data-movement='unknown'] {
  border-style: dashed;
}

.pager {
  display: flex;
  gap: 0.4rem;
}

.pager button {
  font-size: 0.72rem;
  padding: 0.15rem 0.45rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--navy-750);
  color: var(--ink-soft);
  cursor: pointer;
}

.pager button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.facts {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(7.5rem, 100%), 1fr));
  gap: 0.3rem 0.8rem;
  margin: 0;
}

.facts div {
  display: flex;
  flex-direction: column;
  gap: 0.05rem;
  min-width: 0;
}

.facts dt {
  font-size: 0.64rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.facts dd {
  margin: 0;
  font-size: 0.8rem;
  color: var(--ink-soft);
  overflow-wrap: anywhere;
}

.causal {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.35rem;
  font-size: 0.75rem;
  margin: 0;
}

.causal__label {
  font-size: 0.64rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.causal__link {
  font-size: 0.72rem;
  padding: 0.05rem 0.35rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--navy-750);
  color: var(--teal-300);
  cursor: pointer;
}

/* A parent absent from the supplied event window: visibly not a control. */
.causal__missing {
  font-size: 0.72rem;
  padding: 0.05rem 0.35rem;
  border: 1px dashed var(--line);
  border-radius: var(--radius-sm);
  color: var(--ink-muted);
  cursor: default;
}

.failure {
  font-size: 0.76rem;
  color: var(--danger-300);
}

.external {
  border-style: dashed;
}

.json-block {
  margin-top: 0.25rem;
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
  background: var(--surface-inset);
  padding: 0.4rem 0.5rem;
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
}

.json {
  margin: 0;
  font-size: 0.7rem;
  line-height: 1.45;
  color: var(--ink-soft);
  overflow-x: auto;
  max-height: 22rem;
  white-space: pre;
}

.unknown-note {
  font-size: 0.76rem;
  color: var(--amber-300);
}

/* The "Only records at cursor" state is visible text, not a silent filter. */
.filter-note {
  font-size: 0.76rem;
  color: var(--ink-soft);
  border-left: 2px solid var(--teal-400);
  padding-left: 0.5rem;
}
</style>
