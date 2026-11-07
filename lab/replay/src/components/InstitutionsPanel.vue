<script setup lang="ts">
/**
 * Read-only "Institutions" view.
 *
 * Factions, offices and assignments, people's life/legal status, cases, legal
 * orders and the justice/command events that changed them are projections of an
 * already recorded World and event window. The panel never decides a domain
 * outcome: custody is a legal state and is never rendered as guilt, guilt comes
 * only from recorded case findings, suspension keeps the titular assignment,
 * ended assignments stay in history, and a field the snapshot does not contain
 * is shown as unknown.
 *
 * Causal links reuse `resolveCausalParent` over the complete supplied event
 * window, exactly like ScheduledWorkPanel; the selected event is published
 * through the same `select-event` flow.
 */
import { computed, ref } from 'vue'

import { labelCase } from '../format'
import { cursorGroupEmptyText, filterRecordsAtCursor, hiddenUnknownText, isAtCursor } from '../model/tickCursor'
import CursorTick from './CursorTick.vue'
import {
  readInstitutions,
  type ExecutionState,
  type FactionView,
  type GuiltState,
  type InstitutionAssignment,
  type InstitutionOffice,
  type InstitutionOfficeStatus,
  type OrderView,
  type PersonStatusView,
  type TriState,
} from '../model/institutions'
import {
  resolveCausalParent,
  type CausalParentResolution,
  type ScheduledWorkEventView,
} from '../model/projections'
import type { ReplayLabels } from '../model/replay'

const props = withDefaults(
  defineProps<{
    /** Serialized World (replay frame or live snapshot); may be unreadable. */
    world: unknown
    /** Runtime-recorded event window; the replay export carries none. */
    events?: readonly unknown[]
    /** Shared presentation-only tick cursor; null means no tick is selected. */
    cursorTick?: number | null
    /** "Only records at cursor": hide tick-stamped records recorded elsewhere. */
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

const view = computed(() => readInstitutions(props.world, props.labels, props.events))

/** True only when the record's tick is recorded and equals the shared cursor. */
function atCursor(tick: number | null): boolean {
  return isAtCursor(tick, props.cursorTick)
}

function anyAtCursor(ticks: readonly (number | null)[]): boolean {
  return ticks.some((tick) => atCursor(tick))
}

/**
 * The cursor the record lists filter on, or null when the shared switch is off.
 * Only tick-stamped records are filtered: a faction, office, person or case row
 * is a current-state summary and stays visible (its list of records may be
 * empty at the cursor, which the row says in words).
 */
const filterCursor = computed(() => (props.onlyAtCursor ? props.cursorTick : null))
const filterActive = computed(() => filterCursor.value !== null)

/** True when a record tick (or any of a record's ticks) is the cursor. */
function shows(tick: number | null): boolean {
  return filterCursor.value === null || isAtCursor(tick, filterCursor.value)
}

function anyShown(ticks: readonly (number | null)[]): boolean {
  return filterCursor.value === null || ticks.some((tick) => isAtCursor(tick, filterCursor.value))
}

function memberTicks(faction: FactionView): (number | null)[] {
  return faction.members.flatMap((member) => [member.joined, member.left])
}

function assignmentTicks(assignments: readonly InstitutionAssignment[]): (number | null)[] {
  return assignments.flatMap((assignment) => [assignment.start, assignment.end])
}

/** One flat list of every tick-stamped record, so the hidden count is exact. */
const recordTickGroups = computed<readonly (readonly (number | null)[])[]>(() => {
  const groups: (number | null)[][] = []
  for (const faction of view.value.factions) {
    for (const member of faction.members) groups.push([member.joined, member.left])
    for (const office of faction.offices) {
      for (const assignment of office.currentTitular) groups.push([assignment.start, assignment.end])
      for (const assignment of office.currentActing) groups.push([assignment.start, assignment.end])
      for (const assignment of office.recordedAssignments) groups.push([assignment.start, assignment.end])
    }
  }
  for (const person of view.value.people) {
    for (const finding of person.findings) groups.push([finding.tick])
  }
  for (const legalCase of view.value.cases) {
    for (const filing of legalCase.filings) groups.push([filing.tick])
    for (const evidence of legalCase.evidence) groups.push([evidence.tick])
    for (const finding of legalCase.findings) groups.push([finding.tick])
  }
  for (const order of view.value.orders) groups.push([order.issued, order.expiry, order.executedAt])
  for (const entry of view.value.events) groups.push([entry.event.tick])
  return groups
})

/** Records with no recorded tick at all: hidden by the filter and reported. */
const hiddenUnknown = computed(() => {
  if (!filterActive.value) return 0
  return filterRecordsAtCursor(recordTickGroups.value, (ticks) => ticks, filterCursor.value)
    .hiddenUnknown
})

const officeStatusLabel: Record<InstitutionOfficeStatus, string> = {
  filled: 'Titular in post',
  covered_by_acting: 'Acting cover in place',
  titular_suspended_uncovered: 'Titular suspended — uncovered',
  vacant: 'Vacant',
  unknown: 'Status unknown',
}

const executionStateLabel: Record<ExecutionState, string> = {
  executed: 'Executed',
  not_executed: 'Not executed',
  unknown: 'Execution unknown',
}

const selectedEventIndex = ref<number | null>(null)
/**
 * A causal parent that exists in the supplied window but outside this list (a
 * host command that changed no institutional field). It stays selectable and
 * is published through the same `select-event` flow.
 */
const externalSelection = ref<ScheduledWorkEventView | null>(null)

function triText(value: TriState): string {
  return value === null ? 'unknown' : value ? 'yes' : 'no'
}

function suspensionAttr(value: TriState): string {
  return value === null ? 'unknown' : value ? 'true' : 'false'
}

function affiliationText(person: PersonStatusView): string {
  if (person.affiliation === 'independent') return 'Independent · no membership'
  if (person.affiliation === 'affiliated') {
    return `Member · ${person.membershipLabel ?? 'organization unknown'}`
  }
  return 'Affiliation unknown'
}

function guiltLabel(guilt: GuiltState): string {
  if (guilt === 'established') return 'guilt established'
  if (guilt === 'not_established') return 'guilt not established'
  return 'guilt unknown'
}

function holderNames(office: InstitutionOffice): string {
  return office.activeHolders.map((assignment) => assignment.personLabel).join(', ')
}

function officeStatusText(faction: FactionView, office: InstitutionOffice): string {
  if (office.status !== 'covered_by_acting') return officeStatusLabel[office.status]
  // A removed titular and a suspended titular both leave cover in place; the
  // recorded suspension flag decides which sentence is honest.
  return office.suspendedTitular.length > 0
    ? 'Titular suspended — acting cover'
    : 'Acting cover in place (no active titular)'
}

function endReasonText(assignment: InstitutionAssignment): string {
  if (assignment.endReason !== null) return assignment.endReason
  return assignment.end === null ? '—' : 'not recorded'
}

function executionDetail(order: OrderView): string {
  if (order.executionState === 'executed') {
    return order.executedAt === null
      ? 'Executed (tick not recorded)'
      : `Executed at tick ${order.executedAt}`
  }
  if (order.executionState === 'not_executed') return 'Not executed'
  return 'Execution not recorded (unknown)'
}

function eventKey(event: ScheduledWorkEventView, index: number): string {
  return event.id === null ? `event-index-${index}` : `event-${event.id}`
}

function selectEvent(index: number): void {
  setSelection(selectedEventIndex.value === index ? null : index)
}

/** Apply a selection and publish it, so the host reuses its inspector flow. */
function setSelection(index: number | null): void {
  selectedEventIndex.value = index
  externalSelection.value = null
  if (index === null) return
  const entry = view.value.events[index]
  if (entry) emit('select-event', entry.event)
}

/**
 * Resolve every `caused_by` id against the complete event set supplied to the
 * panel, not only this filtered list. Resolution is recorded evidence: a parent
 * is either listed (`scheduled`), present under another rule (`external`) or
 * absent from the supplied window (`missing`).
 */
const causalIndex = computed<ReadonlyMap<number, CausalParentResolution>>(() => {
  const map = new Map<number, CausalParentResolution>()
  for (const entry of view.value.events) {
    for (const id of entry.event.causedBy) {
      if (!map.has(id)) map.set(id, resolveCausalParent(props.events, id))
    }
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

function selectExternal(event: ScheduledWorkEventView): void {
  selectedEventIndex.value = null
  externalSelection.value = event
  emit('select-event', event)
}

/** Follow a recorded causal link; a missing parent is never a live button. */
function followCausalParent(id: number): void {
  const parent = parentOf(id)
  if (parent === undefined || parent.status === 'missing') return
  if (parent.status === 'scheduled') setSelection(parent.index)
  else selectExternal(parent.event)
}
</script>

<template>
  <section class="panel" aria-labelledby="institutions-heading">
    <div class="panel__head">
      <h2 id="institutions-heading">Institutions</h2>
      <p class="hint">
        Factions, offices, people, cases and legal orders exactly as recorded. Read-only: custody is
        never read as guilt, suspension keeps the titular assignment, and an absent field is unknown.
      </p>
    </div>

    <p v-for="note in view.notes" :key="note" class="unknown-note" role="status">{{ note }}</p>

    <p v-if="filterActive" class="filter-note" role="status">
      <template v-if="cursorNotice">
        {{ cursorNotice }}. This filter can only show records the returned window still carries.
      </template>
      <template v-else>Showing records recorded at tick {{ cursorTick }}.</template>
      {{ hiddenUnknownText(hiddenUnknown) }}. Faction, office, person and case rows are current
      state and stay visible.
    </p>

    <div class="group" aria-labelledby="institutions-factions-heading">
      <h3 id="institutions-factions-heading">Factions</h3>
      <ul v-if="view.factions.length > 0" class="factions" role="list">
        <li v-for="faction in view.factions" :key="faction.organizationId" class="faction">
          <p class="row__title">
            <span>{{ faction.name }}</span>
            <span class="mono muted">#{{ faction.organizationId }}</span>
            <span v-if="faction.dissolved === true" class="flag flag--warn">dissolved</span>
            <span v-else-if="faction.dissolved === null" class="flag">dissolved: unknown</span>
            <span v-if="faction.lifecycleMode !== null" class="flag">{{ faction.lifecycleMode }}</span>
          </p>

          <p class="row__line">
            <span class="causal__label">Governance</span>
            <template v-if="faction.governance">
              <span v-if="faction.governance.policy !== null" class="mono">
                {{ faction.governance.policy }}
              </span>
              <span v-else class="muted">policy unknown</span>
              <span v-if="faction.governance.officeId !== null" class="muted">
                · office {{ faction.governance.officeLabel ?? faction.governance.officeId }}
              </span>
              <span v-if="faction.governance.localLimit !== null" class="muted">
                · local limit {{ faction.governance.localLimit }}
              </span>
              <span
                v-for="field in faction.governance.extra"
                :key="field.key"
                class="muted mono"
              >
                · {{ field.key }}: {{ field.value }}
              </span>
            </template>
            <span v-else class="unknown-note">Governance not recorded (unknown).</span>
          </p>

          <div class="block">
            <h4>Members</h4>
            <ul v-if="faction.members.length > 0" class="assignments" role="list">
              <template v-for="member in faction.members" :key="`member-${member.personId}`">
              <li
                v-if="anyShown([member.joined, member.left])"
                :data-current="member.current === true ? 'true' : member.current === false ? 'false' : 'unknown'"
                :data-cursor="anyAtCursor([member.joined, member.left])"
              >
                <span class="assign__person">{{ member.personLabel }}</span>
                <span class="muted mono">joined <CursorTick :tick="member.joined" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" /></span>
                <span v-if="member.current === true" class="flag">current member</span>
                <span v-else-if="member.current === false" class="flag flag--warn">
                  left at <CursorTick :tick="member.left" :cursor-tick="cursorTick"
                    @select-tick="emit('select-tick', $event)" />
                </span>
                <span v-else class="flag">membership period unknown</span>
              </li>
              </template>
            </ul>
            <p v-if="filterActive && faction.members.length > 0 && !anyShown(memberTicks(faction))"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('membership record', cursorTick, cursorNotice) }}
            </p>
            <p v-else-if="faction.members.length === 0 && faction.membersKnown" class="row__line muted">No member recorded.</p>
            <p v-else-if="faction.members.length === 0" class="unknown-note">Members not recorded (unknown, not empty).</p>
          </div>

          <div class="block">
            <h4>Capacities</h4>
            <ul v-if="faction.capacities.length > 0" class="assignments" role="list">
              <li v-for="capacity in faction.capacities" :key="capacity.name">
                <span class="mono">{{ capacity.name }}</span>
                <span class="muted mono">{{ capacity.value ?? 'unknown' }}</span>
              </li>
            </ul>
            <p v-else-if="faction.capacitiesKnown" class="row__line muted">
              No capacity recorded.
            </p>
            <p v-else class="unknown-note">Capacities not recorded (unknown, not empty).</p>
          </div>

          <div v-for="office in faction.offices" :key="`office-${office.officeId}`" class="office">
            <p class="office__name">
              <span>{{ office.officeName }}</span>
              <span class="mono muted">#{{ office.officeId ?? 'unknown' }}</span>
              <span class="muted">· {{ faction.name }}</span>
            </p>
            <p class="office__status" :data-status="office.status">
              {{ officeStatusText(faction, office) }}
            </p>
            <p class="row__line muted">
              cardinality {{ office.cardinality ?? 'unknown' }}
              <span v-if="office.requiredSkills.length > 0">
                · required: {{ office.requiredSkills.join(', ') }}
              </span>
            </p>

            <p v-if="office.activeHolders.length > 0" class="office__holder">
              Active holder: {{ holderNames(office) }}
            </p>
            <p v-else class="office__holder office__holder--none">No active holder recorded.</p>

            <h4>Titular</h4>
            <ul v-if="office.currentTitular.length > 0" class="assignments" role="list">
              <template v-for="assignment in office.currentTitular" :key="`titular-${assignment.personId}`">
              <li
                v-if="anyShown([assignment.start, assignment.end])"
                data-current="true"
                :data-suspension="suspensionAttr(assignment.suspended)"
                :data-cursor="anyAtCursor([assignment.start, assignment.end])"
              >
                <span class="assign__role">Titular</span>
                <span class="assign__person">{{ assignment.personLabel }}</span>
                <span v-if="assignment.suspended === true" class="flag flag--warn">
                  suspended, still titular
                </span>
                <span v-if="assignment.suspended === null" class="flag">suspended: unknown</span>
                <span class="muted mono">start <CursorTick :tick="assignment.start" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" /></span>
              </li>
              </template>
            </ul>
            <p v-if="filterActive && office.currentTitular.length > 0 && !anyShown(assignmentTicks(office.currentTitular))"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('titular record', cursorTick, cursorNotice) }}
            </p>
            <p v-else-if="office.currentTitular.length === 0" class="row__line muted">No current titular recorded.</p>

            <h4>Temporary holders</h4>
            <p v-if="office.currentActing.length === 0" class="row__line muted">
              No current acting holder recorded.
            </p>
            <ul v-else class="assignments" role="list">
              <template v-for="assignment in office.currentActing" :key="`acting-${assignment.personId}`">
              <li
                v-if="anyShown([assignment.start, assignment.end])"
                data-current="true"
                :data-suspension="suspensionAttr(assignment.suspended)"
                :data-cursor="anyAtCursor([assignment.start, assignment.end])"
              >
                <span class="assign__role">Acting</span>
                <span class="assign__person">{{ assignment.personLabel }}</span>
                <span class="flag">temporary service</span>
                <span class="muted mono">start <CursorTick :tick="assignment.start" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" /></span>
              </li>
              </template>
            </ul>
            <p v-if="filterActive && office.currentActing.length > 0 && !anyShown(assignmentTicks(office.currentActing))"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('temporary-holder record', cursorTick, cursorNotice) }}
            </p>

            <h4>Assignment record</h4>
            <ul v-if="office.recordedAssignments.length > 0" class="assignments" role="list">
              <template v-for="(assignment, index) in office.recordedAssignments"
                :key="`assignment-${assignment.personId}-${assignment.start}-${index}`">
              <li
                v-if="anyShown([assignment.start, assignment.end])"
                :data-current="assignment.current ? 'true' : 'false'"
                :data-suspension="suspensionAttr(assignment.suspended)"
                :data-cursor="anyAtCursor([assignment.start, assignment.end])"
              >
                <span class="assign__person">{{ assignment.personLabel }}</span>
                <span class="muted mono">start <CursorTick :tick="assignment.start" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" /></span>
                <span class="muted mono">
                  <template v-if="assignment.current">current</template>
                  <template v-else>
                    end <CursorTick :tick="assignment.end" :cursor-tick="cursorTick"
                      @select-tick="emit('select-tick', $event)" />
                  </template>
                </span>
                <span class="muted">End reason: {{ endReasonText(assignment) }}</span>
                <span class="flag">temporary: {{ triText(assignment.temporary) }}</span>
                <span class="flag">suspended: {{ triText(assignment.suspended) }}</span>
                <span v-if="!assignment.current" class="flag flag--warn">ended</span>
              </li>
              </template>
            </ul>
            <p v-if="filterActive && office.recordedAssignments.length > 0 && !anyShown(assignmentTicks(office.recordedAssignments))"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('assignment record', cursorTick, cursorNotice) }}
            </p>
            <p v-else-if="office.recordedAssignments.length === 0" class="row__line muted">No assignment recorded for this office.</p>
          </div>

          <p v-if="!faction.officesKnown" class="unknown-note">
            Offices not recorded for this faction (unknown, not empty).
          </p>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No faction is recorded in this snapshot. Absence means unknown, not an empty institution set.
      </p>
    </div>

    <div class="group" aria-labelledby="institutions-independents-heading">
      <h3 id="institutions-independents-heading">Independents · no membership</h3>
      <ul v-if="view.independents.length > 0" class="assignments" role="list">
        <li v-for="person in view.independents" :key="`independent-${person.id}`">
          <span class="assign__person">{{ person.name }}</span>
          <span class="chip" :data-kind="person.life">{{ person.life }}</span>
          <span class="chip" :data-kind="person.legal.kind">{{ person.legal.label }}</span>
          <span class="chip" :data-kind="`guilt-${person.guilt}`">{{ guiltLabel(person.guilt) }}</span>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No person is recorded with no membership. An absent membership field is unknown, not
        independent.
      </p>
    </div>

    <div class="group" aria-labelledby="institutions-people-heading">
      <h3 id="institutions-people-heading">People · life and legal status</h3>
      <p class="hint">
        Custody is a legal state, never a guilt finding. Guilt is derived only from recorded case
        findings.
      </p>
      <ul v-if="view.people.length > 0" class="rows" role="list">
        <li v-for="person in view.people" :key="`person-${person.id}`" class="row"
          :data-cursor="anyAtCursor(person.findings.map((finding) => finding.tick))">
          <p class="row__title">
            <span>{{ person.name }}</span>
            <span class="muted">{{ affiliationText(person) }}</span>
          </p>
          <p class="chips">
            <span class="chip" :data-kind="person.life">{{ person.life }}</span>
            <span class="chip" :data-kind="person.legal.kind">{{ person.legal.label }}</span>
            <span class="chip" :data-kind="`guilt-${person.guilt}`">{{ guiltLabel(person.guilt) }}</span>
          </p>
          <p v-if="person.findings.length > 0 && anyShown(person.findings.map((finding) => finding.tick))"
            class="row__line">
            Findings:
            <template v-for="finding in person.findings" :key="`${finding.caseId}-${finding.finding}`">
            <span v-if="shows(finding.tick)" class="mono">
              {{ finding.caseId }}: {{ finding.finding }} (<CursorTick :tick="finding.tick"
                :cursor-tick="cursorTick" @select-tick="emit('select-tick', $event)" />)
            </span>
            </template>
          </p>
          <p v-else-if="person.findings.length > 0 && filterActive"
            :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
            {{ cursorGroupEmptyText('finding', cursorTick, cursorNotice) }}
          </p>
          <p v-else-if="person.findings.length === 0 && person.findingsKnown" class="row__line muted">
            No case finding recorded for this person.
          </p>
          <p v-else-if="person.findings.length === 0" class="unknown-note">
            Case findings not recorded (unknown).
          </p>
        </li>
      </ul>
      <p v-else class="empty" role="status">No person is recorded in this snapshot.</p>
    </div>

    <div class="group" aria-labelledby="institutions-cases-heading">
      <h3 id="institutions-cases-heading">Cases</h3>
      <ul v-if="view.cases.length > 0" class="rows" role="list">
        <li v-for="legalCase in view.cases" :key="`case-${legalCase.id}`" class="row"
          :data-cursor="anyAtCursor([
            ...legalCase.filings.map((filing) => filing.tick),
            ...legalCase.evidence.map((evidence) => evidence.tick),
            ...legalCase.findings.map((finding) => finding.tick),
          ])">
          <p class="row__title">
            <span>Case <span class="mono">{{ legalCase.id }}</span></span>
            <span class="row__status" :data-status="legalCase.stage ?? 'unknown'">
              {{ legalCase.stage ?? 'stage unknown' }}
            </span>
          </p>
          <dl class="facts">
            <div>
              <dt>Allegation</dt>
              <dd class="mono">{{ legalCase.allegation ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Stage since</dt>
              <dd class="mono">{{ legalCase.stageSince ?? 'unknown' }}</dd>
            </div>
            <div>
              <dt>Opened</dt>
              <dd class="mono">{{ legalCase.opened ?? 'unknown' }}</dd>
            </div>
            <div>
              <dt>Subject</dt>
              <dd>{{ legalCase.subjectLabel }}</dd>
            </div>
            <div>
              <dt>Outcome</dt>
              <dd class="mono">{{ legalCase.outcome ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Jurisdiction</dt>
              <dd class="mono">{{ legalCase.jurisdiction ?? 'unknown' }}</dd>
            </div>
            <div>
              <dt>Appeal pending</dt>
              <dd class="mono">{{ triText(legalCase.appealPending) }}</dd>
            </div>
            <div>
              <dt>Deadline</dt>
              <dd class="mono">{{ legalCase.deadline ?? 'not recorded' }}</dd>
            </div>
          </dl>

          <p v-if="legalCase.findings.length > 0 && anyShown(legalCase.findings.map((finding) => finding.tick))"
            class="row__line">
            Findings:
            <template v-for="finding in legalCase.findings" :key="`${finding.caseId}-${finding.finding}`">
            <span v-if="shows(finding.tick)" class="mono">
              {{ finding.caseId }}: {{ finding.finding }} (<CursorTick :tick="finding.tick"
                :cursor-tick="cursorTick" @select-tick="emit('select-tick', $event)" />)
            </span>
            </template>
          </p>
          <p v-else-if="legalCase.findings.length > 0 && filterActive"
            :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
            {{ cursorGroupEmptyText('finding', cursorTick, cursorNotice) }}
          </p>
          <p v-else-if="legalCase.findings.length === 0" class="row__line muted">
            No finding recorded for this case.
          </p>

          <div class="block">
            <h4>Associated offices</h4>
            <ul v-if="legalCase.offices.length > 0" class="assignments" role="list">
              <li v-for="(link, index) in legalCase.offices" :key="`case-office-${index}`">
                <span>
                  {{ link.officeName ?? 'office unknown' }} ·
                  {{ link.organizationLabel ?? 'organization unknown' }}
                </span>
                <span class="muted">{{ link.personLabel ?? 'person unknown' }}</span>
                <span class="flag">{{ link.state ?? 'state unknown' }}</span>
                <span class="muted mono">associated at {{ link.associatedAt ?? 'unknown' }}</span>
                <span v-if="link.restoration" class="muted mono">
                  restored at tick {{ link.restoration.at ?? 'unknown' }} ({{
                    link.restoration.kind ?? 'kind not recorded'
                  }})
                </span>
              </li>
            </ul>
            <p v-else-if="!legalCase.officesKnown" class="unknown-note">
              Associated offices not recorded (unknown).
            </p>
            <p v-else class="row__line muted">No associated office recorded.</p>
          </div>

          <details class="disclosure">
            <summary>Filings ({{ legalCase.filings.length }})</summary>
            <ul v-if="legalCase.filings.length > 0" class="assignments" role="list">
              <template v-for="(filing, index) in legalCase.filings" :key="`filing-${index}`">
              <li v-if="shows(filing.tick)" :data-cursor="atCursor(filing.tick)">
                <span class="mono">{{ filing.stage ?? 'stage unknown' }}</span>
                <span class="muted mono"><CursorTick :tick="filing.tick" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" /></span>
                <span class="muted">{{ filing.note ?? 'note not recorded' }}</span>
              </li>
              </template>
            </ul>
            <p v-if="filterActive && legalCase.filings.length > 0 && !anyShown(legalCase.filings.map((filing) => filing.tick))"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('filing', cursorTick, cursorNotice) }}
            </p>
            <p v-else-if="legalCase.filings.length === 0 && !legalCase.filingsKnown" class="unknown-note">
              Filings not recorded (unknown).
            </p>
            <p v-else-if="legalCase.filings.length === 0" class="row__line muted">No filing recorded.</p>
          </details>

          <details class="disclosure">
            <summary>Evidence ({{ legalCase.evidence.length }})</summary>
            <ul v-if="legalCase.evidence.length > 0" class="assignments" role="list">
              <template v-for="(evidence, index) in legalCase.evidence" :key="`evidence-${index}`">
              <li v-if="shows(evidence.tick)" :data-cursor="atCursor(evidence.tick)">
                <span class="mono">{{ evidence.id ?? 'id not recorded' }}</span>
                <span class="muted">{{ evidence.origin ?? 'origin unknown' }}</span>
                <span class="flag">{{ evidence.polarity ?? 'polarity unknown' }}</span>
                <span class="muted mono"><CursorTick :tick="evidence.tick" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" /></span>
                <span class="muted mono">reliability {{ evidence.reliability ?? 'unknown' }}</span>
                <span class="muted mono">admissible: {{ triText(evidence.admissible) }}</span>
                <span class="muted mono">accessible: {{ triText(evidence.accessible) }}</span>
              </li>
              </template>
            </ul>
            <p v-if="filterActive && legalCase.evidence.length > 0 && !anyShown(legalCase.evidence.map((evidence) => evidence.tick))"
              :class="cursorNotice ? 'unknown-note' : 'row__line muted'">
              {{ cursorGroupEmptyText('evidence', cursorTick, cursorNotice) }}
            </p>
            <p v-else-if="legalCase.evidence.length === 0 && !legalCase.evidenceKnown" class="unknown-note">
              Evidence not recorded (unknown).
            </p>
            <p v-else-if="legalCase.evidence.length === 0" class="row__line muted">No evidence recorded.</p>
          </details>
        </li>
      </ul>
      <p v-else class="empty" role="status">
        No case is recorded in this snapshot. Absence means unknown, not zero.
      </p>
    </div>

    <div class="group" aria-labelledby="institutions-orders-heading">
      <h3 id="institutions-orders-heading">Legal orders</h3>
      <ul v-if="view.orders.length > 0" class="rows" role="list">
        <template v-for="order in view.orders" :key="`order-${order.id}`">
        <li v-if="anyShown([order.issued, order.expiry, order.executedAt])" class="row"
          :data-cursor="anyAtCursor([order.issued, order.expiry, order.executedAt])">
          <p class="row__title">
            <span>Order <span class="mono">#{{ order.id }}</span></span>
            <span class="row__status" :data-status="order.executionState">
              {{ executionStateLabel[order.executionState] }}
            </span>
            <span v-if="order.virtualOnly === true" class="flag">virtual only</span>
          </p>
          <dl class="facts">
            <div>
              <dt>Action</dt>
              <dd class="mono">{{ order.action ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Issuer</dt>
              <dd>{{ order.issuerLabel ?? 'unknown' }}</dd>
            </div>
            <div>
              <dt>Target</dt>
              <dd>{{ order.targetLabel ?? 'unknown' }}</dd>
            </div>
            <div>
              <dt>Jurisdiction</dt>
              <dd class="mono">{{ order.jurisdiction ?? 'unknown' }}</dd>
            </div>
            <div>
              <dt>Issued</dt>
              <dd class="mono"><CursorTick :tick="order.issued" :cursor-tick="cursorTick"
                @select-tick="emit('select-tick', $event)" /></dd>
            </div>
            <div>
              <dt>Expiry</dt>
              <dd class="mono">
                <CursorTick v-if="order.expiry !== null" :tick="order.expiry" :cursor-tick="cursorTick"
                  @select-tick="emit('select-tick', $event)" />
                <span v-else>none recorded</span>
              </dd>
            </div>
            <div>
              <dt>Executor</dt>
              <dd>{{ order.executorLabel ?? 'not recorded' }}</dd>
            </div>
            <div>
              <dt>Execution</dt>
              <dd class="mono">
                <template v-if="order.executionState === 'executed' && order.executedAt !== null">
                  <CursorTick :tick="order.executedAt" :cursor-tick="cursorTick" prefix="Executed at "
                    @select-tick="emit('select-tick', $event)" />
                </template>
                <template v-else>{{ executionDetail(order) }}</template>
              </dd>
            </div>
          </dl>
          <p v-if="order.executionInputIds.length > 0" class="row__line">
            Execution inputs:
            <span class="mono muted">{{ order.executionInputIds.join(', ') }}</span>
          </p>
        </li>
        </template>
      </ul>
      <p v-if="filterActive && view.orders.length > 0 && !anyShown(view.orders.flatMap((order) => [order.issued, order.expiry, order.executedAt]))"
        :class="cursorNotice ? 'unknown-note' : 'empty'" role="status">
        {{ cursorGroupEmptyText('legal order', cursorTick, cursorNotice) }}
      </p>
      <p v-else-if="view.orders.length === 0" class="empty" role="status">
        No legal order is recorded in this snapshot. Absence means unknown, not zero.
      </p>
    </div>

    <div class="group" aria-labelledby="institutions-events-heading">
      <h3 id="institutions-events-heading">Institution events</h3>
      <p class="hint">
        Recorded justice and command events whose payload or recorded effects changed institutions,
        offices, cases, orders or people. Select one to inspect it in the existing causal/inspector
        flow; causes are resolved against the complete supplied event window.
      </p>
      <ul v-if="view.events.length > 0" class="rows events" role="list">
        <template v-for="(entry, index) in view.events" :key="eventKey(entry.event, index)">
        <li v-if="shows(entry.event.tick)"
          :data-cursor="atCursor(entry.event.tick)">
          <div class="row__head">
            <CursorTick :tick="entry.event.tick" :cursor-tick="cursorTick"
              @select-tick="emit('select-tick', $event)" />
            <button
              type="button"
              class="row__toggle row__toggle--event"
              :aria-expanded="selectedEventIndex === index"
              :aria-controls="`institution-event-${eventKey(entry.event, index)}`"
              :class="{ 'row__toggle--selected': selectedEventIndex === index }"
              @click="selectEvent(index)"
            >
              <span class="row__title">
                <span>{{ labelCase(entry.event.rawKind) }}</span>
                <span class="flag">{{ entry.scheduledJustice ? 'justice rule' : 'host command' }}</span>
                <span v-if="!entry.event.knownKind" class="flag flag--warn">unrecognised kind</span>
              </span>
              <span class="row__line mono muted">
                {{ entry.event.rawKind }} · {{ entry.event.ruleId }}
              </span>
              <span class="row__line">{{ entry.event.message ?? 'No message recorded.' }}</span>
            </button>
          </div>

          <p v-if="entry.changedPaths.length > 0" class="causal">
            <span class="causal__label">Changed</span>
            <span class="mono muted">{{ entry.changedPaths.join(', ') }}</span>
          </p>

          <p class="causal">
            <span class="causal__label">Caused by</span>
            <template v-if="entry.event.causedBy.length > 0">
              <template v-for="causeId in entry.event.causedBy" :key="`cause-${causeId}`">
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
            <span v-else class="muted">No causal link recorded for this event.</span>
          </p>

          <div
            v-if="selectedEventIndex === index"
            :id="`institution-event-${eventKey(entry.event, index)}`"
            class="json-block"
          >
            <dl class="facts">
              <div>
                <dt>Kind (as recorded)</dt>
                <dd class="mono">{{ entry.event.rawKind }}</dd>
              </div>
              <div>
                <dt>Rule</dt>
                <dd class="mono">{{ entry.event.ruleId }}</dd>
              </div>
              <div>
                <dt>Changed paths</dt>
                <dd class="mono">
                  {{ entry.changedPaths.length > 0 ? entry.changedPaths.join(', ') : 'none recorded' }}
                </dd>
              </div>
              <div>
                <dt>Recorded effects</dt>
                <dd class="mono">{{ entry.event.effectCount }}</dd>
              </div>
            </dl>
            <pre class="json mono">{{ JSON.stringify(entry.event.raw, null, 2) }}</pre>
          </div>
        </li>
        </template>
      </ul>
      <p v-if="filterActive && view.events.length > 0 && !anyShown(view.events.map((entry) => entry.event.tick))"
        :class="cursorNotice ? 'unknown-note' : 'empty'" role="status">
        {{ cursorGroupEmptyText('institution event', cursorTick, cursorNotice) }}
      </p>
      <p v-else-if="view.events.length === 0" class="empty" role="status">
        No institution event is recorded in this snapshot. The view does not claim this is the
        complete runtime history.
      </p>

      <div v-if="externalSelection" class="json-block external" role="status">
        <p class="row__title">
          <span class="mono muted">tick {{ externalSelection.tick ?? '—' }}</span>
          <span>{{ labelCase(externalSelection.rawKind) }}</span>
          <span class="flag">outside this list</span>
        </p>
        <p class="hint">
          Causal parent event {{ externalSelection.id ?? '—' }} is recorded under
          <span class="mono">{{ externalSelection.ruleId }}</span>, not as an institutional change. It
          is shown as recorded; no outcome is inferred from it.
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
.block {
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

.empty {
  font-size: 0.78rem;
  color: var(--ink-muted);
  border: 1px dashed var(--line);
  border-radius: var(--radius-sm);
  padding: 0.45rem 0.6rem;
}

.factions,
.rows,
.assignments,
.chips {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
}

.chips {
  flex-direction: row;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.faction,
.row,
.office {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  padding: 0.45rem 0.55rem;
  background: var(--surface-sunken);
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
}

.office {
  background: var(--surface-inset);
  margin-top: 0.15rem;
}

/* A row or assignment recorded at the shared cursor; CursorTick also renders
   the visible "at cursor" text, so this outline is never the only signal. */
.row[data-cursor='true'],
.assignments li[data-cursor='true'],
.events > li[data-cursor='true'] {
  outline: 1px solid var(--teal-400);
  outline-offset: 2px;
}

/* The tick button is a sibling of the row toggle, never nested inside it. */
.row__head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem;
}

.row__head .row__toggle {
  flex: 1 1 12rem;
  min-width: 0;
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

.office__name {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem;
  font-size: 0.82rem;
  font-weight: 600;
  color: var(--ink);
}

.office__status,
.office__holder {
  font-size: 0.74rem;
  color: var(--ink-muted);
  margin: 0;
}

.office__status[data-status='filled'] {
  color: var(--ok-400);
}

.office__status[data-status='covered_by_acting'] {
  color: var(--amber-300);
}

.office__status[data-status='titular_suspended_uncovered'] {
  color: var(--danger-300);
}

.office__holder {
  color: var(--ink-soft);
}

.office__holder--none {
  color: var(--ink-muted);
  font-style: italic;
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
  min-width: 3.2rem;
}

.assign__person {
  font-weight: 600;
  color: var(--ink);
}

.row__status,
.chip,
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

.row__status[data-status='filled'],
.row__status[data-status='executed'],
.chip[data-kind='alive'],
.chip[data-kind='free'],
.chip[data-kind='guilt-not_established'] {
  color: var(--ok-400);
  border-color: var(--ok-400);
}

.row__status[data-status='detained'],
.chip[data-kind='detained'],
.row__status[data-status='not_executed'] {
  color: var(--amber-300);
  border-color: var(--amber-400);
}

.chip[data-kind='dead'],
.chip[data-kind='convicted'],
.chip[data-kind='guilt-established'],
.row__status[data-status='titular_suspended_uncovered'] {
  color: var(--danger-300);
  border-color: var(--danger-500);
}

.chip[data-kind='unknown'],
.chip[data-kind='guilt-unknown'],
.flag[data-suspension='unknown'] {
  border-style: dashed;
}

.flag--warn {
  color: var(--amber-300);
  border-color: var(--amber-400);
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

.disclosure {
  border-top: 1px solid var(--line-soft);
  padding-top: 0.35rem;
  font-size: 0.75rem;
  color: var(--ink-soft);
}

.disclosure summary {
  cursor: pointer;
  color: var(--ink-muted);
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
