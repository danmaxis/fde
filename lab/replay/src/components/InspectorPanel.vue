<script setup lang="ts">
import { computed } from 'vue'

import { labelCase, quantityText } from '../format'
import type { ReplayDocument } from '../model/replay'
import type {
  ContractView,
  OfficeView,
  PersonView,
  ShipmentView,
} from '../model/projections'

const props = defineProps<{
  document: ReplayDocument
  people: readonly PersonView[]
  offices: readonly OfficeView[]
  contracts: readonly ContractView[]
  shipments: readonly ShipmentView[]
  selectedPersonId: number | null
  selectedAccountId: number | null
}>()

const emit = defineEmits<{
  (event: 'select-person', id: number): void
}>()

const scale = computed(() => props.document.quantityScale)

const selectedPerson = computed<PersonView | null>(
  () => props.people.find((person) => person.id === props.selectedPersonId) ?? null,
)

const selectedAccountLabel = computed(() => {
  if (props.selectedAccountId === null) return null
  return (
    props.document.labels.accounts[String(props.selectedAccountId)] ?? `Account ${props.selectedAccountId}`
  )
})

const officeStatusLabel: Record<OfficeView['status'], string> = {
  filled: 'Titular in post',
  covered_by_acting: 'Titular suspended — acting cover',
  titular_suspended_uncovered: 'Titular suspended — uncovered',
  vacant: 'Vacant',
  unknown: 'Status unknown',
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

function affiliationText(person: PersonView): string {
  if (person.affiliation === 'independent') return 'Independent (no affiliation)'
  if (person.affiliation === 'affiliated') return `Affiliated · ${person.organizationLabel ?? 'organization unknown'}`
  return 'Affiliation unknown'
}
</script>

<template>
  <div class="inspectors">
    <section class="panel" aria-labelledby="people-heading">
      <div class="panel__head">
        <h2 id="people-heading">People</h2>
        <p class="hint">Independents carry no faction tag; select one to inspect recorded state.</p>
      </div>

      <ul v-if="people.length > 0" class="people" role="list">
        <li v-for="person in people" :key="person.id">
          <button
            type="button"
            class="person"
            :class="{
              'person--selected': person.id === selectedPersonId,
              'person--independent': person.affiliation === 'independent',
            }"
            :aria-pressed="person.id === selectedPersonId"
            @click="emit('select-person', person.id)"
          >
            <span class="person__name">{{ person.name }}</span>
            <span class="person__affil">{{ affiliationText(person) }}</span>
            <span class="person__state">
              <span class="chip" :data-kind="person.life">{{ person.life }}</span>
              <span class="chip" :data-kind="person.legalStatus.legalStatus">
                {{ person.legalStatus.legalStatus }}
              </span>
            </span>
          </button>
        </li>
      </ul>
      <p v-else class="empty" role="status">No people recorded in this frame's snapshot.</p>

      <div v-if="selectedPerson" class="detail">
        <h3>{{ selectedPerson.name }}</h3>
        <dl class="facts">
          <div>
            <dt>Affiliation</dt>
            <dd>{{ affiliationText(selectedPerson) }}</dd>
          </div>
          <div>
            <dt>Life</dt>
            <dd>{{ labelCase(selectedPerson.life) }}</dd>
          </div>
          <div>
            <dt>Legal</dt>
            <dd>{{ selectedPerson.legalStatus.label }}</dd>
          </div>
          <div>
            <dt>Guilt</dt>
            <dd>
              {{
                selectedPerson.legalStatus.guilt === 'established'
                  ? 'Established by conviction'
                  : selectedPerson.legalStatus.guilt === 'not_established'
                    ? 'Not established'
                    : 'Unknown'
              }}
            </dd>
          </div>
          <div>
            <dt>Activity</dt>
            <dd>
              <template v-if="selectedPerson.activity">
                {{ labelCase(selectedPerson.activity.kind) }}
                <span v-if="selectedPerson.activity.remaining !== null" class="mono">
                  ({{ selectedPerson.activity.remaining }} left)
                </span>
              </template>
              <template v-else>Idle / not recorded</template>
            </dd>
          </div>
          <div>
            <dt>Account in focus</dt>
            <dd>{{ selectedAccountLabel ?? 'None selected' }}</dd>
          </div>
        </dl>

        <h4>Needs (0–100)</h4>
        <ul class="needs">
          <li v-for="need in selectedPerson.needs" :key="need.key">
            <span class="needs__label">{{ need.label }}</span>
            <span class="needs__meter" aria-hidden="true">
              <span
                class="needs__fill"
                :style="{ width: need.value === null ? '0%' : `${need.value}%` }"
                :data-unknown="need.value === null ? 'true' : 'false'"
              ></span>
            </span>
            <span class="needs__value mono">{{ need.value === null ? '—' : need.value }}</span>
          </li>
        </ul>
      </div>
    </section>

    <section class="panel" aria-labelledby="offices-heading">
      <div class="panel__head">
        <h2 id="offices-heading">Offices</h2>
        <p class="hint">Suspension keeps the titular assignment; temporary acting cover is separate.</p>
      </div>

      <ul v-if="offices.length > 0" class="offices">
        <li v-for="office in offices" :key="`${office.organizationId}-${office.officeId}`" class="office">
          <p class="office__name">
            {{ office.officeName }}
            <span class="office__org">{{ office.organizationLabel }}</span>
          </p>
          <p class="office__status" :data-status="office.status">
            {{ officeStatusLabel[office.status] }}
          </p>
          <ul class="assignments">
            <li v-for="entry in office.titular" :key="`t-${entry.personId}`">
              <span class="assign__role">Titular</span>
              <span class="assign__person">{{ entry.personLabel }}</span>
              <span v-if="entry.suspended" class="flag flag--warn">suspended</span>
              <span v-if="entry.custody" class="flag flag--custody">in custody</span>
              <span v-if="entry.temporary" class="flag">temporary</span>
            </li>
            <li v-for="entry in office.acting" :key="`a-${entry.personId}`">
              <span class="assign__role">Acting</span>
              <span class="assign__person">{{ entry.personLabel }}</span>
              <span v-if="entry.temporary" class="flag">temporary service</span>
              <span v-if="entry.custody" class="flag flag--custody">in custody</span>
            </li>
            <li v-if="office.titular.length === 0 && office.acting.length === 0" class="assign--none">
              No assignment recorded in this frame.
            </li>
          </ul>
        </li>
      </ul>
      <p v-else class="empty" role="status">No offices recorded in this frame's snapshot.</p>
    </section>

    <section class="panel" aria-labelledby="contracts-heading">
      <div class="panel__head">
        <h2 id="contracts-heading">Contracts</h2>
        <p class="hint">Status, arrears and the last settled period come straight from the export.</p>
      </div>

      <ul v-if="contracts.length > 0" class="rows">
        <li v-for="contract in contracts" :key="contract.id" class="row">
          <p class="row__title">
            Contract {{ contract.id }}
            <span class="row__status" :data-status="contract.status">
              {{ contractStatusLabel[contract.status] }}
            </span>
          </p>
          <dl class="facts facts--compact">
            <div>
              <dt>Customer</dt>
              <dd>{{ contract.customerLabel }}</dd>
            </div>
            <div>
              <dt>Provider</dt>
              <dd>{{ contract.providerLabel }}</dd>
            </div>
            <div>
              <dt>Wage / period</dt>
              <dd class="mono">{{ quantityText(contract.wagePerPeriod, scale) }}</dd>
            </div>
            <div>
              <dt>Quantity / period</dt>
              <dd class="mono">{{ quantityText(contract.quantityPerPeriod, scale) }}</dd>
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
              <dt>Arrears (periods)</dt>
              <dd class="mono">{{ contract.arrearsPeriods ?? '—' }}</dd>
            </div>
            <div v-if="contract.failureCause !== null">
              <dt>Failure cause</dt>
              <dd class="mono">{{ contract.failureCause }}</dd>
            </div>
          </dl>
        </li>
      </ul>
      <p v-else class="empty" role="status">No contracts recorded in this frame's snapshot.</p>
    </section>

    <section class="panel" aria-labelledby="shipments-heading">
      <div class="panel__head">
        <h2 id="shipments-heading">Shipments</h2>
        <p class="hint">Transit is a recorded estimate; arrival is a separate event.</p>
      </div>

      <ul v-if="shipments.length > 0" class="rows">
        <li v-for="shipment in shipments" :key="shipment.id" class="row">
          <p class="row__title">
            Shipment {{ shipment.id }}
            <span class="row__status" :data-status="shipment.status">
              {{ shipmentStatusLabel[shipment.status] }}
            </span>
          </p>
          <dl class="facts facts--compact">
            <div>
              <dt>Route</dt>
              <dd>{{ shipment.fromLabel }} → {{ shipment.toLabel }}</dd>
            </div>
            <div>
              <dt>Cargo</dt>
              <dd>{{ shipment.resourceLabel }} · <span class="mono">{{ quantityText(shipment.quantity, scale) }}</span></dd>
            </div>
            <div>
              <dt>Dispatched</dt>
              <dd class="mono">{{ shipment.dispatchedAt ?? '—' }}</dd>
            </div>
            <div>
              <dt>Arrival</dt>
              <dd class="mono">{{ shipment.arrivalAt ?? '—' }}</dd>
            </div>
          </dl>
          <p v-if="shipment.status === 'unknown'" class="unknown-note">
            Recorded status “{{ shipment.rawStatus }}” is not a recognised shipment state.
          </p>
        </li>
      </ul>
      <p v-else class="empty" role="status">No shipments recorded in this frame's snapshot.</p>
    </section>

    <section class="panel" aria-labelledby="snapshot-heading">
      <div class="panel__head">
        <h2 id="snapshot-heading">Snapshot scope</h2>
        <p class="hint">
          This frame carries one full serialized World. The panels above read selected fields; the
          complete snapshot is available from the JSON disclosure at the end of the page.
        </p>
      </div>
      <dl class="facts">
        <div>
          <dt>Account in focus</dt>
          <dd>{{ selectedAccountLabel ?? 'None selected' }}</dd>
        </div>
        <div>
          <dt>People in snapshot</dt>
          <dd class="mono">{{ people.length === 0 ? '—' : people.length }}</dd>
        </div>
        <div>
          <dt>Offices in snapshot</dt>
          <dd class="mono">{{ offices.length === 0 ? '—' : offices.length }}</dd>
        </div>
        <div>
          <dt>Contracts in snapshot</dt>
          <dd class="mono">{{ contracts.length === 0 ? '—' : contracts.length }}</dd>
        </div>
        <div>
          <dt>Shipments in snapshot</dt>
          <dd class="mono">{{ shipments.length === 0 ? '—' : shipments.length }}</dd>
        </div>
      </dl>
    </section>
  </div>
</template>

<style scoped>
.inspectors {
  display: grid;
  gap: 0.75rem;
  grid-template-columns: repeat(auto-fit, minmax(min(19rem, 100%), 1fr));
}

.panel {
  display: flex;
  flex-direction: column;
  gap: 0.55rem;
  padding: 0.8rem 0.9rem;
  background: var(--navy-800);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  min-width: 0;
}

.panel__head {
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
}

h2 {
  font-size: 0.76rem;
  letter-spacing: 0.15em;
  text-transform: uppercase;
  color: var(--teal-300);
}

.hint {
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

.people,
.offices,
.rows {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
}

.person {
  width: 100%;
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 0.1rem 0.5rem;
  text-align: left;
  font: inherit;
  font-size: 0.82rem;
  padding: 0.4rem 0.55rem;
  background: var(--navy-750);
  border: 1px solid var(--line-soft);
  border-left: 3px solid var(--line);
  border-radius: var(--radius-sm);
  color: var(--ink-soft);
  cursor: pointer;
}

.person--independent {
  border-left-color: var(--amber-600);
}

.person--selected {
  border-color: var(--teal-400);
  background: color-mix(in srgb, var(--teal-500) 12%, var(--navy-800));
  color: var(--ink);
}

.person__name {
  font-weight: 600;
  color: var(--ink);
}

.person__affil {
  grid-column: 1 / -1;
  font-size: 0.72rem;
  color: var(--ink-muted);
}

.person__state {
  display: flex;
  gap: 0.25rem;
  align-items: center;
}

.chip {
  font-size: 0.64rem;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  padding: 0.05rem 0.32rem;
  border-radius: 999px;
  border: 1px solid var(--line);
  color: var(--ink-muted);
}

.chip[data-kind='alive'] {
  color: var(--ok-400);
  border-color: color-mix(in srgb, var(--ok-400) 30%, transparent);
}

.chip[data-kind='dead'],
.chip[data-kind='convicted'] {
  color: var(--danger-300);
  border-color: color-mix(in srgb, var(--danger-500) 45%, transparent);
}

.chip[data-kind='detained'] {
  color: var(--amber-300);
  border-color: color-mix(in srgb, var(--amber-400) 40%, transparent);
}

.detail {
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
  border-top: 1px solid var(--line-soft);
  padding-top: 0.5rem;
}

h3 {
  font-size: 0.85rem;
}

h4 {
  font-size: 0.68rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.facts {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(8rem, 100%), 1fr));
  gap: 0.3rem 0.8rem;
  margin: 0;
}

.facts--compact {
  grid-template-columns: repeat(auto-fit, minmax(min(7rem, 100%), 1fr));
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

.needs {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
}

.needs li {
  display: grid;
  grid-template-columns: minmax(3.5rem, 5.5rem) minmax(0, 1fr) 2rem;
  align-items: center;
  gap: 0.5rem;
  font-size: 0.75rem;
}

.needs__label {
  color: var(--ink-muted);
}

.needs__meter {
  height: 6px;
  background: var(--navy-900);
  border-radius: 999px;
  overflow: hidden;
  border: 1px solid var(--line-soft);
}

.needs__fill {
  display: block;
  height: 100%;
  background: var(--teal-500);
}

.needs__fill[data-unknown='true'] {
  background: repeating-linear-gradient(
    45deg,
    color-mix(in srgb, var(--ink-muted) 35%, transparent) 0,
    color-mix(in srgb, var(--ink-muted) 35%, transparent) 3px,
    transparent 3px,
    transparent 6px
  );
}

.needs__value {
  text-align: right;
  color: var(--ink-soft);
}

.office,
.row {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  padding: 0.45rem 0.55rem;
  background: var(--navy-750);
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
}

.office__name,
.row__title {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.4rem;
  font-size: 0.84rem;
  font-weight: 600;
  color: var(--ink);
}

.office__org {
  font-size: 0.72rem;
  font-weight: 500;
  color: var(--ink-muted);
}

.office__status {
  font-size: 0.74rem;
  color: var(--ink-muted);
}

.office__status[data-status='covered_by_acting'] {
  color: var(--amber-300);
}

.office__status[data-status='titular_suspended_uncovered'] {
  color: var(--danger-300);
}

.office__status[data-status='filled'] {
  color: var(--ok-400);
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
.row__status[data-status='delivered'] {
  color: var(--ok-400);
  border-color: color-mix(in srgb, var(--ok-400) 35%, transparent);
}

.row__status[data-status='suspended'],
.row__status[data-status='in_transit'],
.row__status[data-status='blocked'] {
  color: var(--amber-300);
  border-color: color-mix(in srgb, var(--amber-400) 40%, transparent);
}

.row__status[data-status='failed'],
.row__status[data-status='lost'] {
  color: var(--danger-300);
  border-color: color-mix(in srgb, var(--danger-500) 45%, transparent);
}

.assignments {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.2rem;
}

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
  min-width: 3.4rem;
}

.assign__person {
  font-weight: 600;
  color: var(--ink);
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
  border-color: color-mix(in srgb, var(--amber-400) 40%, transparent);
}

.flag--custody {
  color: var(--danger-300);
  border-color: color-mix(in srgb, var(--danger-500) 40%, transparent);
}

.assign--none {
  color: var(--ink-muted);
  font-style: italic;
}

.unknown-note {
  font-size: 0.75rem;
  color: var(--amber-300);
}
</style>
