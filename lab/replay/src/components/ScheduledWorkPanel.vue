<script setup lang="ts">
/**
 * Read-only "Scheduled work" view.
 *
 * Everything on screen is a projection of an already recorded World and event
 * window: production receipts, the local-contract lifecycle and the events the
 * `world.production.v1` / `world.contracts.v1` rules recorded. This panel never
 * simulates a period, infers stock, or decides an outcome. Unknown, unsupported,
 * temporarily unavailable and denied reasons stay distinct and are shown
 * verbatim; a blocked or unreadable value is never displayed as zero.
 */
import { computed, ref } from 'vue'

import { labelCase, quantityText } from '../format'
import {
  readScheduledWork,
  type BlockedReasonView,
  type ContractView,
  type ProductionOutcome,
  type ProductionReceiptView,
  type ScheduledWorkEventView,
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
    labels?: ReplayLabels
  }>(),
  {
    events: () => [],
    labels: () => ({ accounts: {}, resources: {}, people: {}, organizations: {} }),
  },
)

const emit = defineEmits<{
  (event: 'select-event', selected: ScheduledWorkEventView): void
}>()

const view = computed(() => readScheduledWork(props.world, props.labels, props.events))
const scale = computed(() => props.quantityScale)

const selectedEventIndex = ref<number | null>(null)
const openReceipt = ref<number | null>(null)

const outcomeLabel: Record<ProductionOutcome, string> = {
  registered: 'Registered',
  completed: 'Completed',
  blocked: 'Blocked',
  unknown: 'Unrecognised outcome',
}

const contractStatusLabel: Record<ContractView['status'], string> = {
  active: 'Active',
  suspended: 'Suspended',
  failed: 'Failed',
  cancelled: 'Cancelled',
  inactive: 'Inactive',
  unknown: 'Unknown',
}

function selectEvent(index: number): void {
  setSelection(selectedEventIndex.value === index ? null : index)
}

/** Apply a selection and publish it, so a host can reuse its inspector flow. */
function setSelection(index: number | null): void {
  selectedEventIndex.value = index
  if (index === null) return
  const selected = view.value.events[index]
  if (selected) emit('select-event', selected)
}

/** Follow a recorded `caused_by` link to the parent event, when it is listed. */
function selectEventById(id: number): void {
  const index = view.value.events.findIndex((event) => event.id === id)
  if (index >= 0) setSelection(index)
}

function eventKey(event: ScheduledWorkEventView, index: number): string {
  return event.id === null ? `index-${index}` : `event-${event.id}`
}

function toggleReceipt(index: number): void {
  openReceipt.value = openReceipt.value === index ? null : index
}

function receiptKey(receipt: ProductionReceiptView, index: number): string {
  return receipt.sequence === null ? `receipt-index-${index}` : `receipt-${receipt.sequence}`
}

function reasonState(reason: BlockedReasonView): string {
  return reason.state === null ? 'unrecorded' : reason.state
}
</script>

<template>
  <section class="panel" aria-labelledby="scheduled-work-heading">
    <div class="panel__head">
      <h2 id="scheduled-work-heading">Scheduled work</h2>
      <p class="hint">
        Production receipts, contract periods and the events the scheduled-work rules recorded.
        Read-only: the browser projects the snapshot and never decides a domain outcome.
      </p>
    </div>

    <p v-for="note in view.notes" :key="note" class="unknown-note" role="status">{{ note }}</p>

    <div class="group" aria-labelledby="scheduled-receipts-heading">
      <h3 id="scheduled-receipts-heading">Production receipts</h3>
      <p class="hint">
        {{ view.receipts.length }} recorded receipt(s) in this snapshot.
      </p>
      <ul v-if="view.receipts.length > 0" class="rows" role="list">
        <li v-for="(receipt, index) in view.receipts" :key="receiptKey(receipt, index)" class="row">
          <button
            type="button"
            class="row__toggle"
            :aria-expanded="openReceipt === index"
            :aria-controls="`scheduled-receipt-${receiptKey(receipt, index)}`"
            @click="toggleReceipt(index)"
          >
            <span class="row__title">
              <span class="mono">#{{ receipt.sequence ?? '—' }}</span>
              <span class="muted mono">tick {{ receipt.tick ?? '—' }}</span>
              <span class="row__status" :data-status="receipt.outcome">
                {{ outcomeLabel[receipt.outcome] }}
              </span>
            </span>
            <span class="row__line mono">{{ receipt.inputId ?? 'input id not recorded' }}</span>
            <span class="row__line">
              {{ receipt.recipeLabel }}
              <span v-if="receipt.command !== null" class="muted">· {{ labelCase(receipt.command) }}</span>
              <span class="muted">· {{ receipt.outputLabel }}</span>
            </span>
          </button>

          <ul v-if="receipt.blocked.length > 0" class="reasons" role="list">
            <li v-for="(reason, reasonIndex) in receipt.blocked" :key="`${reason.tag}-${reasonIndex}`">
              <span class="reason" :data-state="reasonState(reason)">{{ reason.label }}</span>
              <span v-if="reason.resourceId !== null" class="muted"> · resource {{ reason.resourceId }}</span>
              <span
                v-for="quantity in reason.quantities"
                :key="quantity.field"
                class="mono muted"
              > · {{ labelCase(quantity.field) }} {{ quantityText(quantity.value, scale) }}</span>
            </li>
          </ul>
          <p v-else-if="receipt.outcome === 'blocked'" class="unknown-note">
            Blocked with no reason recorded in the snapshot. Not shown as a known cause.
          </p>
          <p v-if="receipt.outcome === 'unknown'" class="unknown-note">
            Recorded outcome “{{ receipt.rawOutcome }}” is not a known production outcome.
          </p>

          <div
            v-if="openReceipt === index"
            :id="`scheduled-receipt-${receiptKey(receipt, index)}`"
            class="json-block"
          >
            <dl v-if="receipt.inputs.length > 0" class="facts">
              <div v-for="(input, inputIndex) in receipt.inputs" :key="inputIndex">
                <dt>Input {{ input.resourceId ?? '?' }}</dt>
                <dd class="mono">{{ quantityText(input.quantity, scale) }}</dd>
              </div>
            </dl>
            <pre class="json mono">{{ JSON.stringify(receipt.raw, null, 2) }}</pre>
          </div>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No production receipts are recorded in this snapshot. Absence means unknown, not zero.
      </p>
    </div>

    <div class="group" aria-labelledby="scheduled-contracts-heading">
      <h3 id="scheduled-contracts-heading">Contract lifecycle</h3>
      <p class="hint">
        Status, arrears and period terms come straight from the exported contract record.
      </p>
      <ul v-if="view.contracts.length > 0" class="rows" role="list">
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
              <dt>Arrears (periods)</dt>
              <dd class="mono">{{ contract.arrearsPeriods ?? '—' }}</dd>
            </div>
            <div>
              <dt>Last paid period</dt>
              <dd class="mono">{{ contract.lastPaidPeriod ?? '—' }}</dd>
            </div>
            <div>
              <dt>Next period</dt>
              <dd class="mono">{{ contract.nextPeriod ?? '—' }}</dd>
            </div>
            <div>
              <dt>Period length</dt>
              <dd class="mono">{{ contract.periodTicks ?? '—' }}</dd>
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
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No contracts are recorded in this snapshot. Absence means unknown, not zero.
      </p>
    </div>

    <div class="group" aria-labelledby="scheduled-events-heading">
      <h3 id="scheduled-events-heading">Scheduled-work events</h3>
      <p class="hint">
        Only events recorded under <span class="mono">world.production.v1</span> or
        <span class="mono">world.contracts.v1</span>. Select one to inspect its recorded cause and
        causal links; nothing is inferred.
      </p>
      <ul v-if="view.events.length > 0" class="rows events" role="list">
        <li v-for="(event, index) in view.events" :key="eventKey(event, index)">
          <button
            type="button"
            class="row__toggle row__toggle--event"
            :aria-expanded="selectedEventIndex === index"
            :aria-controls="`scheduled-event-${eventKey(event, index)}`"
            :class="{ 'row__toggle--selected': selectedEventIndex === index }"
            @click="selectEvent(index)"
          >
            <span class="row__title">
              <span class="mono muted">tick {{ event.tick ?? '—' }}</span>
              <span>{{ labelCase(event.rawKind) }}</span>
              <span v-if="!event.knownKind" class="flag flag--warn">unrecognised kind</span>
            </span>
            <span class="row__line">{{ event.message ?? 'No message recorded.' }}</span>
            <span class="row__line mono muted">{{ event.ruleId }}</span>
          </button>

          <ul v-if="event.blocked.length > 0" class="reasons" role="list">
            <li v-for="(reason, reasonIndex) in event.blocked" :key="`${reason.tag}-${reasonIndex}`">
              <span class="reason" :data-state="reasonState(reason)">{{ reason.label }}</span>
              <span v-if="reason.resourceId !== null" class="muted"> · resource {{ reason.resourceId }}</span>
              <span
                v-for="quantity in reason.quantities"
                :key="quantity.field"
                class="mono muted"
              > · {{ labelCase(quantity.field) }} {{ quantityText(quantity.value, scale) }}</span>
            </li>
          </ul>

          <div
            v-if="selectedEventIndex === index"
            :id="`scheduled-event-${eventKey(event, index)}`"
            class="json-block"
          >
            <dl class="facts">
              <div>
                <dt>Kind (as recorded)</dt>
                <dd class="mono">{{ event.rawKind }}</dd>
              </div>
              <div>
                <dt>Reason code</dt>
                <dd class="mono">{{ event.reasonCode ?? '—' }}</dd>
              </div>
              <div>
                <dt>Recorded cause</dt>
                <dd class="mono">{{ event.cause ?? '—' }}</dd>
              </div>
              <div>
                <dt>Contract</dt>
                <dd class="mono">{{ event.contractId ?? '—' }}</dd>
              </div>
              <div>
                <dt>Shipment</dt>
                <dd class="mono">{{ event.shipmentId ?? '—' }}</dd>
              </div>
              <div>
                <dt>Period</dt>
                <dd class="mono">{{ event.period ?? '—' }}</dd>
              </div>
              <div>
                <dt>Schedule</dt>
                <dd class="mono">{{ event.scheduleId ?? '—' }}</dd>
              </div>
              <div>
                <dt>Receipt sequence</dt>
                <dd class="mono">{{ event.receiptSequence ?? '—' }}</dd>
              </div>
              <div>
                <dt>Recorded effects</dt>
                <dd class="mono">{{ event.effectCount }}</dd>
              </div>
            </dl>

            <p class="causal">
              <span class="causal__label">Caused by</span>
              <template v-if="event.causedBy.length > 0">
                <button
                  v-for="causeId in event.causedBy"
                  :key="`cause-${causeId}`"
                  type="button"
                  class="causal__link mono"
                  @click="selectEventById(causeId)"
                >
                  event {{ causeId }}
                </button>
              </template>
              <span v-else class="muted">No causal link recorded for this event.</span>
            </p>

            <p v-if="!event.knownKind" class="unknown-note">
              “{{ event.rawKind }}” is not a kind this viewer names; the record is shown as written.
            </p>

            <pre class="json mono">{{ JSON.stringify(event.raw, null, 2) }}</pre>
          </div>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No scheduled-work events are recorded in this snapshot. The view does not claim this is the
        complete runtime history.
      </p>
    </div>
  </section>
</template>

<style scoped>
.panel {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 0.8rem 0.9rem;
  background: rgba(16, 28, 45, 0.7);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  min-width: 0;
}

.panel__head {
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
}

.group {
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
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

.hint,
.muted {
  font-size: 0.73rem;
  color: var(--ink-muted);
}

.empty {
  font-size: 0.78rem;
  color: var(--ink-muted);
  border: 1px dashed var(--line);
  border-radius: var(--radius-sm);
  padding: 0.45rem 0.6rem;
}

.rows,
.reasons {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
}

.row {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  padding: 0.45rem 0.55rem;
  background: rgba(8, 15, 26, 0.45);
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
}

.row__toggle {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
  text-align: left;
  font: inherit;
  padding: 0;
  background: none;
  border: 0;
  color: var(--ink-soft);
  cursor: pointer;
}

.row__toggle--selected {
  border-left: 2px solid var(--teal-400);
  padding-left: 0.4rem;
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

.row__status {
  font-size: 0.66rem;
  text-transform: uppercase;
  letter-spacing: 0.07em;
  padding: 0.05rem 0.35rem;
  border-radius: 999px;
  border: 1px solid var(--line);
  color: var(--ink-muted);
  font-weight: 600;
}

.row__status[data-status='active'],
.row__status[data-status='completed'],
.row__status[data-status='registered'] {
  color: var(--ok-400);
  border-color: rgba(111, 202, 143, 0.35);
}

.row__status[data-status='suspended'],
.row__status[data-status='blocked'] {
  color: var(--amber-300);
  border-color: rgba(247, 192, 92, 0.4);
}

.row__status[data-status='failed'],
.row__status[data-status='cancelled'] {
  color: var(--danger-300);
  border-color: rgba(226, 99, 95, 0.45);
}

.reason {
  display: inline-block;
  font-size: 0.73rem;
  font-family: var(--mono);
  padding: 0.05rem 0.35rem;
  border-radius: var(--radius-sm);
  border: 1px solid var(--line);
  color: var(--ink-soft);
}

/* State is always written out; colour is redundant emphasis, never the signal. */
.reason[data-state='denied'] {
  color: var(--danger-300);
  border-color: rgba(226, 99, 95, 0.45);
}

.reason[data-state='temporarily_unavailable'] {
  color: var(--amber-300);
  border-color: rgba(247, 192, 92, 0.4);
}

.reason[data-state='unsupported'],
.reason[data-state='unknown'],
.reason[data-state='unrecorded'] {
  color: var(--ink-muted);
  border-color: var(--line);
  border-style: dashed;
}

.failure {
  font-size: 0.76rem;
  color: var(--danger-300);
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

.flag {
  font-size: 0.63rem;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  padding: 0.02rem 0.3rem;
  border-radius: 999px;
  border: 1px solid var(--line);
  color: var(--ink-muted);
}

.flag--warn {
  color: var(--amber-300);
  border-color: rgba(247, 192, 92, 0.4);
}

.json-block {
  margin-top: 0.25rem;
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
  background: rgba(4, 10, 18, 0.75);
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
</style>
