/**
 * Read-only institutional projections over an already recorded snapshot.
 *
 * Factions, offices and assignments, people's life/legal status, cases, legal
 * orders and the justice/command events that changed them are projected from
 * the serialized `World` and the runtime's recorded event window. Nothing here
 * decides a domain outcome: custody is never read as guilt, eligibility is never
 * computed, and every field the snapshot does not contain stays `unknown`
 * instead of defaulting to false, zero or an empty list.
 *
 * Causal-parent resolution is deliberately NOT reimplemented: the panel reuses
 * `resolveCausalParent` from `./projections`, exactly like ScheduledWorkPanel.
 */

import {
  readEventView,
  type ScheduledWorkEventView,
} from './projections'
import type { ReplayLabels } from './replay'
import { personDisplayName } from './personNames'

export type TriState = boolean | null
export type LifeState = 'alive' | 'dead' | 'unknown'
export type LegalStatusKind = 'free' | 'detained' | 'convicted' | 'acquitted' | 'unknown'
export type GuiltState = 'established' | 'not_established' | 'unknown'
export type InstitutionOfficeStatus =
  | 'filled'
  | 'covered_by_acting'
  | 'titular_suspended_uncovered'
  | 'vacant'
  | 'unknown'
export type ExecutionState = 'executed' | 'not_executed' | 'unknown'

const EMPTY_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

function asRecord(value: unknown): Record<string, unknown> | null {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return null
  return value as Record<string, unknown>
}

function asArray(value: unknown): unknown[] {
  return Array.isArray(value) ? value : []
}

function asCount(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null
}

function asString(value: unknown): string | null {
  return typeof value === 'string' ? value : null
}

function asFlag(value: unknown): TriState {
  return typeof value === 'boolean' ? value : null
}

/** Stable numeric ordering for serde map keys that arrive as strings. */
function byNumericKey(a: [string, unknown], b: [string, unknown]): number {
  const left = Number(a[0])
  const right = Number(b[0])
  if (Number.isFinite(left) && Number.isFinite(right)) return left - right
  return a[0].localeCompare(b[0])
}

function scalarText(value: unknown): string {
  if (typeof value === 'string') return value
  if (typeof value === 'boolean') return String(value)
  if (typeof value === 'number' && Number.isSafeInteger(value)) return String(value)
  const text = JSON.stringify(value)
  return text === undefined ? String(value) : text
}

type PersonNameResolver = (id: number | null) => string

/**
 * Names come from the export labels when present, else the name the World
 * recorded (with stable display aliases for generated Person N placeholders),
 * else the stable id. Custom recorded names must not be discarded.
 */
function personNameResolver(
  labels: ReplayLabels,
  people: Record<string, unknown>,
): PersonNameResolver {
  return (id) => {
    if (id === null) return 'Person not recorded'
    const record = asRecord(people[String(id)])
    const recorded = record ? asString(record.name) : null
    return labels.people[String(id)] ?? personDisplayName(id, recorded)
  }
}

function organizationLabel(
  labels: ReplayLabels,
  organizations: Record<string, unknown>,
  id: number | null,
  fallbackName?: unknown,
): string {
  if (id === null) return 'Organization not recorded'
  const record = asRecord(organizations[String(id)])
  const name = record ? asString(record.name) : asString(fallbackName)
  return labels.organizations[String(id)] ?? name ?? `Organization ${id}`
}

// ---------------------------------------------------------------------------
// Governance, members and capacities
// ---------------------------------------------------------------------------

export interface GovernanceFieldView {
  readonly key: string
  /** Recorded scalar verbatim; structures stay JSON text rather than guessed. */
  readonly value: string
}

export interface GovernanceView {
  readonly policy: string | null
  readonly officeId: number | null
  readonly officeLabel: string | null
  readonly localLimit: number | null
  /** Recorded governance fields this view does not name, in wire order. */
  readonly extra: readonly GovernanceFieldView[]
  readonly raw: unknown
}

export interface MemberView {
  readonly personId: number
  readonly personLabel: string
  readonly joined: number | null
  readonly left: number | null
  /** `left === null` is a current member; a recorded tick is a former member. */
  readonly current: boolean | null
}

export interface CapacityView {
  readonly name: string
  readonly value: number | null
}

function readGovernance(
  raw: unknown,
  officeLabels: ReadonlyMap<number, string>,
): GovernanceView | null {
  const record = asRecord(raw)
  if (!record) return null
  const officeId = asCount(record.office)
  const extra: GovernanceFieldView[] = []
  for (const [key, value] of Object.entries(record)) {
    if (key === 'policy' || key === 'office' || key === 'local_limit') continue
    extra.push({ key, value: scalarText(value) })
  }
  return {
    policy: asString(record.policy),
    officeId,
    officeLabel: officeId === null ? null : (officeLabels.get(officeId) ?? null),
    localLimit: asCount(record.local_limit),
    extra,
    raw,
  }
}

function readMembers(raw: unknown, personName: PersonNameResolver): MemberView[] {
  return asArray(raw).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record) return []
    const personId = asCount(record.person)
    if (personId === null) return []
    const left =
      record.left === null || record.left === undefined ? null : asCount(record.left)
    const leftKnown = 'left' in record
    return [
      {
        personId,
        personLabel: personName(personId),
        joined: asCount(record.joined),
        left,
        current: leftKnown ? left === null : null,
      },
    ]
  })
}

function readCapacities(raw: unknown): CapacityView[] {
  return asArray(raw).flatMap((entry) => {
    const pair = asArray(entry)
    if (pair.length !== 2) return []
    const name = asString(pair[0])
    if (name === null) return []
    return [{ name, value: asCount(pair[1]) }]
  })
}

// ---------------------------------------------------------------------------
// Offices and assignments
// ---------------------------------------------------------------------------

export interface InstitutionAssignment {
  readonly personId: number
  readonly personLabel: string
  readonly start: number | null
  readonly end: number | null
  readonly endReason: string | null
  /** Recorded flag; null when the wire did not write it. */
  readonly temporary: TriState
  /** Recorded flag; null when the wire did not write it. */
  readonly suspended: TriState
  /** `end === null`: the assignment is still in the seat record (suspension keeps it). */
  readonly current: boolean
  /** Current and not suspended; null when the suspension flag is unrecorded. */
  readonly active: TriState
}

function readAssignments(raw: unknown, personName: PersonNameResolver): InstitutionAssignment[] {
  return asArray(raw).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record) return []
    const personId = asCount(record.person)
    if (personId === null) return []
    const end = record.end === null || record.end === undefined ? null : asCount(record.end)
    const suspended = 'suspended' in record ? asFlag(record.suspended) : null
    const current = end === null
    return [
      {
        personId,
        personLabel: personName(personId),
        start: asCount(record.start),
        end,
        endReason: asString(record.end_reason),
        temporary: 'temporary' in record ? asFlag(record.temporary) : null,
        suspended,
        current,
        active: current ? (suspended === null ? null : !suspended) : false,
      },
    ]
  })
}

export interface InstitutionOffice {
  readonly officeId: number | null
  readonly officeName: string
  readonly cardinality: number | null
  readonly requiredSkills: readonly string[]
  /** Every recorded assignment, including ended ones; history is never hidden. */
  readonly titular: readonly InstitutionAssignment[]
  readonly acting: readonly InstitutionAssignment[]
  readonly history: readonly InstitutionAssignment[]
  readonly currentTitular: readonly InstitutionAssignment[]
  readonly currentActing: readonly InstitutionAssignment[]
  readonly suspendedTitular: readonly InstitutionAssignment[]
  /**
   * Every distinct recorded assignment (titular, acting and history), so an
   * ended assignment is never hidden even if a World omitted a list.
   */
  readonly recordedAssignments: readonly InstitutionAssignment[]
  /** Whoever holds the office right now: active titulars, else current cover. */
  readonly activeHolders: readonly InstitutionAssignment[]
  readonly status: InstitutionOfficeStatus
  readonly titularKnown: boolean
  readonly actingKnown: boolean
  readonly historyKnown: boolean
}

function officeStatus(
  currentTitular: readonly InstitutionAssignment[],
  currentActing: readonly InstitutionAssignment[],
  suspendedTitular: readonly InstitutionAssignment[],
  activeHolders: readonly InstitutionAssignment[],
): InstitutionOfficeStatus {
  if (activeHolders.length > 0) {
    return currentTitular.some((entry) => entry.active === true) ? 'filled' : 'covered_by_acting'
  }
  if (currentTitular.some((entry) => entry.active === null)) return 'unknown'
  if (currentActing.some((entry) => entry.active === null)) return 'unknown'
  if (suspendedTitular.length > 0) return 'titular_suspended_uncovered'
  return 'vacant'
}

function assignmentKey(assignment: InstitutionAssignment): string {
  return [
    assignment.personId,
    assignment.start ?? 'unknown',
    assignment.end ?? 'current',
    assignment.endReason ?? 'no-reason',
    String(assignment.temporary),
    String(assignment.suspended),
  ].join('|')
}

/**
 * Deduplicate the same wire assignment recorded in several lists (an ended
 * acting entry is often also appended to `history`) without dropping any
 * distinct record. Ordering is deterministic: start, then end, then person.
 */
function unionAssignments(assignments: readonly InstitutionAssignment[]): InstitutionAssignment[] {
  const seen = new Set<string>()
  const unique: InstitutionAssignment[] = []
  for (const assignment of assignments) {
    const key = assignmentKey(assignment)
    if (seen.has(key)) continue
    seen.add(key)
    unique.push(assignment)
  }
  return unique.sort((left, right) => {
    const leftStart = left.start ?? Number.MAX_SAFE_INTEGER
    const rightStart = right.start ?? Number.MAX_SAFE_INTEGER
    if (leftStart !== rightStart) return leftStart - rightStart
    const leftEnd = left.end ?? Number.MAX_SAFE_INTEGER
    const rightEnd = right.end ?? Number.MAX_SAFE_INTEGER
    if (leftEnd !== rightEnd) return leftEnd - rightEnd
    return left.personId - right.personId
  })
}

function readOffices(rawOrg: Record<string, unknown>, personName: PersonNameResolver): InstitutionOffice[] {
  return asArray(rawOrg.offices).flatMap((rawOffice) => {
    const office = asRecord(rawOffice)
    if (!office) return []
    const titular = readAssignments(office.titular, personName)
    const acting = readAssignments(office.acting, personName)
    const history = readAssignments(office.history, personName)
    const currentTitular = titular.filter((entry) => entry.current)
    const currentActing = acting.filter((entry) => entry.current)
    const suspendedTitular = currentTitular.filter((entry) => entry.suspended === true)
    const activeHolders = currentTitular.filter((entry) => entry.active === true)
    // Only a confirmed active acting assignment covers the office; an
    // unrecorded suspension flag is unknown, not an assumed holder.
    const activeCover = currentActing.filter((entry) => entry.active === true)
    const holders = activeHolders.length > 0 ? activeHolders : activeCover
    const status = officeStatus(currentTitular, currentActing, suspendedTitular, holders)
    const recordedAssignments = unionAssignments([...titular, ...acting, ...history])
    return [
      {
        officeId: asCount(office.id),
        officeName: asString(office.name) ?? 'Office not recorded',
        cardinality: asCount(office.cardinality),
        requiredSkills: asArray(office.required_skills).flatMap((skill) => {
          const text = asString(skill)
          return text === null ? [] : [text]
        }),
        titular,
        acting,
        history,
        currentTitular,
        currentActing,
        suspendedTitular,
        recordedAssignments,
        activeHolders: holders,
        status,
        titularKnown: 'titular' in office,
        actingKnown: 'acting' in office,
        historyKnown: 'history' in office,
      },
    ]
  })
}

// ---------------------------------------------------------------------------
// People
// ---------------------------------------------------------------------------

export interface FindingView {
  readonly caseId: string
  readonly finding: string
  readonly tick: number | null
  readonly subjectId: number | null
}

export interface LegalStatusView {
  readonly kind: LegalStatusKind
  readonly sinceTick: number | null
  readonly label: string
  readonly raw: unknown
}

export interface PersonStatusView {
  readonly id: number
  readonly name: string
  readonly affiliation: 'independent' | 'affiliated' | 'unknown'
  readonly membershipId: number | null
  readonly membershipLabel: string | null
  readonly life: LifeState
  readonly legal: LegalStatusView
  /**
   * Derived only from recorded case findings. Custody alone never establishes
   * guilt and never clears it.
   */
  readonly guilt: GuiltState
  readonly findings: readonly FindingView[]
  readonly findingsKnown: boolean
}

function readLife(raw: unknown): LifeState {
  if (raw === 'alive') return 'alive'
  if (raw === 'dead') return 'dead'
  const record = asRecord(raw)
  if (record && 'dead' in record) return 'dead'
  return 'unknown'
}

export function readLegalStatus(raw: unknown): LegalStatusView {
  const status = asRecord(raw)
  if (status === null) {
    if (raw === 'free') return { kind: 'free', sinceTick: null, label: 'Free', raw }
    return { kind: 'unknown', sinceTick: null, label: 'Unknown legal status', raw }
  }
  const detained = asRecord(status.detained)
  if (detained) {
    const since = asCount(detained.since)
    return {
      kind: 'detained',
      sinceTick: since,
      label: since === null ? 'In custody (since tick unknown)' : `In custody since tick ${since}`,
      raw,
    }
  }
  const convicted = asRecord(status.convicted)
  if (convicted) {
    const at = asCount(convicted.at)
    return {
      kind: 'convicted',
      sinceTick: at,
      label: at === null ? 'Convicted' : `Convicted at tick ${at}`,
      raw,
    }
  }
  const acquitted = asRecord(status.acquitted)
  if (acquitted) {
    const at = asCount(acquitted.at)
    return {
      kind: 'acquitted',
      sinceTick: at,
      label: at === null ? 'Acquitted' : `Acquitted at tick ${at}`,
      raw,
    }
  }
  return { kind: 'unknown', sinceTick: null, label: 'Unknown legal status', raw }
}

function readFindings(justice: Record<string, unknown> | null): FindingView[] {
  if (!justice) return []
  return asArray(justice.effects).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record) return []
    const finding = asRecord(record.LegalFinding)
    if (!finding) return []
    const caseId = asString(finding.case_id)
    const verdict = asString(finding.finding)
    if (caseId === null || verdict === null) return []
    return [
      {
        caseId,
        finding: verdict,
        tick: asCount(finding.tick),
        subjectId: asCount(finding.subject),
      },
    ]
  })
}

function guiltFromFindings(findings: readonly FindingView[]): GuiltState {
  if (findings.some((finding) => finding.finding === 'guilty')) return 'established'
  if (findings.some((finding) => finding.finding === 'innocent')) return 'not_established'
  return 'unknown'
}

function readPeople(
  people: Record<string, unknown>,
  organizations: Record<string, unknown>,
  findings: readonly FindingView[],
  findingsKnown: boolean,
  labels: ReplayLabels,
  personName: PersonNameResolver,
): PersonStatusView[] {
  return Object.entries(people)
    .sort(byNumericKey)
    .flatMap(([key, rawPerson]) => {
      const id = asCount(Number(key))
      const person = asRecord(rawPerson)
      if (id === null || !person) return []

      const relations = asRecord(person.relations)
      const membershipRecorded = relations !== null && 'membership' in relations
      const membershipId = relations ? asCount(relations.membership) : null
      const affiliated = membershipRecorded && relations.membership !== null && membershipId !== null
      const independent = membershipRecorded && relations.membership === null
      const affiliation: PersonStatusView['affiliation'] = affiliated
        ? 'affiliated'
        : independent
          ? 'independent'
          : 'unknown'

      // Only findings recorded against this person; a finding without a
      // recorded subject is not attributed to anyone.
      const owned = findings.filter((finding) => finding.subjectId === id)
      return [
        {
          id,
          name: personName(id),
          affiliation,
          membershipId: affiliated ? membershipId : null,
          membershipLabel: affiliated
            ? organizationLabel(labels, organizations, membershipId)
            : null,
          life: readLife(person.life),
          legal: readLegalStatus(person.legal_status),
          guilt: guiltFromFindings(owned),
          findings: owned,
          findingsKnown,
        },
      ]
    })
}

// ---------------------------------------------------------------------------
// Cases
// ---------------------------------------------------------------------------

export interface CaseEvidenceView {
  readonly id: string | null
  readonly origin: string | null
  readonly polarity: string | null
  readonly reliability: number | null
  readonly admissible: TriState
  readonly accessible: TriState
  readonly tick: number | null
  readonly allegation: string | null
}

export interface CaseFilingView {
  readonly stage: string | null
  readonly tick: number | null
  readonly authorityId: number | null
  readonly authorityLabel: string | null
  readonly note: string | null
}

export interface RestorationView {
  readonly at: number | null
  readonly kind: string | null
  readonly inputId: string | null
  readonly replacementStartedPersonId: number | null
}

export interface CaseOfficeLinkView {
  readonly organizationId: number | null
  readonly organizationLabel: string | null
  readonly officeId: number | null
  readonly officeName: string | null
  readonly personId: number | null
  readonly personLabel: string | null
  readonly associatedAt: number | null
  readonly started: number | null
  readonly state: string | null
  readonly restoration: RestorationView | null
}

export interface CaseView {
  readonly id: string
  readonly allegation: string | null
  readonly stage: string | null
  readonly stageSince: number | null
  readonly opened: number | null
  readonly subjectId: number | null
  readonly subjectLabel: string
  readonly outcome: string | null
  readonly jurisdiction: string | null
  readonly appealPending: TriState
  readonly deadline: number | null
  readonly reputationDelta: number | null
  readonly evidence: readonly CaseEvidenceView[]
  readonly evidenceKnown: boolean
  readonly filings: readonly CaseFilingView[]
  readonly filingsKnown: boolean
  readonly offices: readonly CaseOfficeLinkView[]
  readonly officesKnown: boolean
  readonly findings: readonly FindingView[]
  readonly raw: unknown
}

function readEvidence(raw: unknown): CaseEvidenceView[] {
  return asArray(raw).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record) return []
    return [
      {
        id: asString(record.id),
        origin: asString(record.origin),
        polarity: asString(record.polarity),
        reliability: asCount(record.reliability),
        admissible: 'admissible' in record ? asFlag(record.admissible) : null,
        accessible: 'accessible' in record ? asFlag(record.accessible) : null,
        tick: asCount(record.tick),
        allegation: asString(record.allegation),
      },
    ]
  })
}

function readFilings(
  raw: unknown,
  labels: ReplayLabels,
  organizations: Record<string, unknown>,
): CaseFilingView[] {
  return asArray(raw).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record) return []
    const authorityId = asCount(record.authority)
    return [
      {
        stage: asString(record.stage),
        tick: asCount(record.tick),
        authorityId,
        authorityLabel:
          authorityId === null
            ? null
            : organizationLabel(labels, organizations, authorityId),
        note: asString(record.note),
      },
    ]
  })
}

function readRestoration(raw: unknown): RestorationView | null {
  const record = asRecord(raw)
  if (!record) return null
  return {
    at: asCount(record.at),
    kind: asString(record.kind),
    inputId: asString(record.input_id),
    replacementStartedPersonId: asCount(record.replacement_started),
  }
}

function readCaseOffices(
  rawAssignments: unknown,
  caseId: string,
  organizations: Record<string, unknown>,
  labels: ReplayLabels,
  personName: PersonNameResolver,
): CaseOfficeLinkView[] {
  return asArray(rawAssignments).flatMap((entry) => {
    const record = asRecord(entry)
    if (!record || asString(record.case_id) !== caseId) return []
    const organizationId = asCount(record.organization)
    const officeId = asCount(record.office)
    const personId = asCount(record.person)
    const officeName =
      organizationId === null || officeId === null
        ? null
        : readOffices(asRecord(organizations[String(organizationId)]) ?? {}, personName).find(
            (office) => office.officeId === officeId,
          )?.officeName ?? null
    return [
      {
        organizationId,
        organizationLabel:
          organizationId === null
            ? null
            : organizationLabel(labels, organizations, organizationId),
        officeId,
        officeName,
        personId,
        personLabel: personId === null ? null : personName(personId),
        associatedAt: asCount(record.associated_at),
        started: asCount(record.started),
        state: asString(record.state),
        restoration: readRestoration(record.restoration),
      },
    ]
  })
}

function readCases(
  justice: Record<string, unknown> | null,
  worldCases: Record<string, unknown> | null,
  organizations: Record<string, unknown>,
  findings: readonly FindingView[],
  labels: ReplayLabels,
  personName: PersonNameResolver,
  notes: string[],
): CaseView[] {
  if (!justice) return []
  const rawCases = asRecord(justice.cases)
  if (!rawCases) {
    notes.push('This World records no justice cases; cases are unknown, not empty.')
    return []
  }
  const assignments = worldCases ? worldCases.assignments : undefined
  const assignmentsKnown = worldCases !== null && 'assignments' in worldCases

  return Object.entries(rawCases).flatMap(([caseId, rawCase]) => {
    const legalCase = asRecord(rawCase)
    if (!legalCase) return []
    const subjectId = asCount(legalCase.subject)
    const offices = readCaseOffices(assignments, caseId, organizations, labels, personName)
    return [
      {
        id: caseId,
        allegation: asString(legalCase.allegation),
        stage: asString(legalCase.stage),
        stageSince: asCount(legalCase.stage_since),
        opened: asCount(legalCase.opened),
        subjectId,
        subjectLabel: subjectId === null ? 'Subject not recorded' : personName(subjectId),
        outcome: asString(legalCase.outcome),
        jurisdiction: asString(legalCase.jurisdiction),
        appealPending: 'appeal_pending' in legalCase ? asFlag(legalCase.appeal_pending) : null,
        deadline: asCount(legalCase.deadline),
        reputationDelta:
          typeof legalCase.reputation_delta === 'number' &&
          Number.isSafeInteger(legalCase.reputation_delta)
            ? legalCase.reputation_delta
            : null,
        evidence: readEvidence(legalCase.evidence),
        evidenceKnown: 'evidence' in legalCase,
        filings: readFilings(legalCase.filings, labels, organizations),
        filingsKnown: 'filings' in legalCase,
        offices,
        officesKnown: assignmentsKnown,
        findings: findings.filter((finding) => finding.caseId === caseId),
        raw: legalCase,
      },
    ]
  })
}

// ---------------------------------------------------------------------------
// Legal orders
// ---------------------------------------------------------------------------

export interface OrderView {
  readonly id: number
  readonly action: string | null
  readonly issuerId: number | null
  readonly issuerLabel: string | null
  readonly targetId: number | null
  readonly targetLabel: string | null
  readonly executorId: number | null
  readonly executorLabel: string | null
  readonly jurisdiction: string | null
  readonly issued: number | null
  readonly expiry: number | null
  readonly executedAt: number | null
  readonly executed: TriState
  readonly executionState: ExecutionState
  readonly virtualOnly: TriState
  /** Recorded execution input ids that targeted this order. */
  readonly executionInputIds: readonly string[]
  readonly raw: unknown
}

function executionInputIds(worldCases: Record<string, unknown> | null, orderId: number): string[] {
  const inputs = worldCases ? asRecord(worldCases.order_inputs) : null
  if (!inputs) return []
  const ids: string[] = []
  for (const [inputId, rawEntry] of Object.entries(inputs)) {
    const entry = asRecord(rawEntry)
    const input = entry ? asRecord(entry.input) : null
    if (input && asCount(input.order_id) === orderId) ids.push(inputId)
  }
  return ids
}

function readOrders(
  justice: Record<string, unknown> | null,
  worldCases: Record<string, unknown> | null,
  organizations: Record<string, unknown>,
  labels: ReplayLabels,
  personName: PersonNameResolver,
  notes: string[],
): OrderView[] {
  if (!justice) return []
  if (!('orders' in justice)) {
    notes.push('This World records no legal orders; orders are unknown, not empty.')
    return []
  }
  return asArray(justice.orders).flatMap((entry) => {
    const order = asRecord(entry)
    if (!order) return []
    const id = asCount(order.id)
    if (id === null) return []
    const issuerId = asCount(order.issuer)
    const targetId = asCount(order.target)
    const executorId = asCount(order.executor)
    const executed = 'executed' in order ? asFlag(order.executed) : null
    return [
      {
        id,
        action: asString(order.action),
        issuerId,
        issuerLabel:
          issuerId === null ? null : organizationLabel(labels, organizations, issuerId),
        targetId,
        targetLabel: targetId === null ? null : personName(targetId),
        executorId,
        executorLabel:
          executorId === null ? null : organizationLabel(labels, organizations, executorId),
        jurisdiction: asString(order.jurisdiction),
        issued: asCount(order.issued),
        expiry: asCount(order.expiry),
        executedAt: asCount(order.executed_at),
        executed,
        executionState:
          executed === null ? 'unknown' : executed ? 'executed' : 'not_executed',
        virtualOnly: 'virtual_only' in order ? asFlag(order.virtual_only) : null,
        executionInputIds: executionInputIds(worldCases, id),
        raw: order,
      },
    ]
  })
}

// ---------------------------------------------------------------------------
// Institution events
// ---------------------------------------------------------------------------

const INSTITUTION_PATH_PREFIXES = [
  '/institutions',
  '/justice',
  '/cases',
  '/people',
  '/status',
] as const

export interface InstitutionEventView {
  readonly event: ScheduledWorkEventView
  /** Recorded effect paths that changed institutional, case or person state. */
  readonly changedPaths: readonly string[]
  /** True when the event was recorded by the justice rule, false for a host command. */
  readonly scheduledJustice: boolean
}

function effectPaths(event: ScheduledWorkEventView): string[] {
  const record = asRecord(event.raw)
  const effects = record ? asArray(record.effects) : []
  return effects.flatMap((entry) => {
    const effect = asRecord(entry)
    const path = effect ? asString(effect.path) : null
    return path === null ? [] : [path]
  })
}

function touchesInstitutions(path: string): boolean {
  return INSTITUTION_PATH_PREFIXES.some(
    (prefix) => path === prefix || path.startsWith(`${prefix}/`),
  )
}

function payloadKind(event: ScheduledWorkEventView): string | null {
  const record = asRecord(event.raw)
  const inputs = record ? asRecord(record.inputs) : null
  const payload = inputs ? asRecord(inputs.payload) : null
  return payload ? asString(payload.kind) : null
}

/**
 * Select the recorded events that changed institutional, case, order or person
 * state. Relevance is recorded evidence, not a domain decision: a justice-rule
 * event always counts, and a host command counts when its recorded payload kind
 * or its effect paths touch those sections. Events that changed nothing are not
 * invented into the list.
 */
export function readInstitutionEvents(events: unknown): InstitutionEventView[] {
  const views: InstitutionEventView[] = []
  for (const entry of asArray(events)) {
    const event = readEventView(entry)
    if (event === null) continue
    const changedPaths = effectPaths(event).filter(touchesInstitutions)
    const scheduledJustice = event.ruleId === 'world.justice.v1'
    const command = event.ruleId.startsWith('runtime.command.')
    const kind = payloadKind(event)
    const commandRelevant = command && (kind === 'justice' || kind === 'status' || changedPaths.length > 0)
    if (!scheduledJustice && !commandRelevant) continue
    views.push({ event, changedPaths, scheduledJustice })
  }
  return views
}

/**
 * Which already-inspected World section a selected event changed, so the host
 * can reuse its raw inspector. Reads recorded effect paths first (institution
 * state outranks the generic case/justice history), then the recorded rule and
 * command payload kind. Returns null when nothing recorded points at a section
 * the snapshot actually has; it never guesses one.
 */
export function focusSectionForEvent(
  event: ScheduledWorkEventView,
  worldSections: readonly string[],
): string | null {
  const available = new Set(worldSections)
  const priority: ReadonlyArray<readonly [string, string]> = [
    ['/institutions', 'institutions'],
    ['/cases', 'cases'],
    ['/justice', 'justice'],
    ['/people', 'people'],
    ['/status', 'status'],
  ]
  const paths = effectPaths(event)
  for (const [prefix, section] of priority) {
    if (!available.has(section)) continue
    if (paths.some((path) => path === prefix || path.startsWith(`${prefix}/`))) return section
  }

  if (event.ruleId === 'world.production.v1' && available.has('production_journal')) {
    return 'production_journal'
  }
  if (event.ruleId === 'world.contracts.v1' && available.has('contract_journal')) {
    return 'contract_journal'
  }
  if (event.ruleId === 'world.justice.v1' && available.has('justice')) return 'justice'

  const kind = payloadKind(event)
  if (kind === 'justice' && available.has('justice')) return 'justice'
  if (kind === 'status' && available.has('status')) return 'status'
  return null
}

// ---------------------------------------------------------------------------
// Factions and the whole view
// ---------------------------------------------------------------------------

export interface FactionView {
  readonly organizationId: number
  readonly name: string
  readonly governance: GovernanceView | null
  readonly members: readonly MemberView[]
  readonly membersKnown: boolean
  readonly capacities: readonly CapacityView[]
  readonly capacitiesKnown: boolean
  readonly offices: readonly InstitutionOffice[]
  readonly officesKnown: boolean
  readonly lifecycleMode: string | null
  readonly dissolved: TriState
  readonly legitimacy: number | null
  readonly cohesion: number | null
  readonly resilience: number | null
  readonly history: readonly string[]
  readonly raw: unknown
}

export interface InstitutionsView {
  readonly factions: readonly FactionView[]
  readonly people: readonly PersonStatusView[]
  readonly independents: readonly PersonStatusView[]
  readonly cases: readonly CaseView[]
  readonly orders: readonly OrderView[]
  readonly events: readonly InstitutionEventView[]
  readonly notes: readonly string[]
}

/**
 * Compose the read-only institutions view from one snapshot. `worldSnapshot` is
 * the serialized World (from a replay frame or a live snapshot) and `events` is
 * the runtime's recorded event window. Nothing is simulated or inferred.
 */
export function readInstitutions(
  worldSnapshot: unknown,
  labels: ReplayLabels = EMPTY_LABELS,
  events: unknown = [],
): InstitutionsView {
  const world = asRecord(worldSnapshot)
  const notes: string[] = []
  if (!world) {
    notes.push(
      'World snapshot is unreadable; factions, people, cases and orders show unknown rather than zero.',
    )
    return {
      factions: [],
      people: [],
      independents: [],
      cases: [],
      orders: [],
      events: readInstitutionEvents(events),
      notes,
    }
  }

  const institutions = asRecord(world.institutions)
  const people = asRecord(world.people)
  const justice = asRecord(world.justice)
  const worldCases = asRecord(world.cases)

  if (!institutions) {
    notes.push('This World records no institutions; factions and offices are unknown, not empty.')
  }
  if (!people) {
    notes.push("This World records no people; life and legal status are unknown, not empty.")
  }
  if (!justice) {
    notes.push('This World records no justice records; cases and orders are unknown, not empty.')
  }

  const organizations = institutions ? asRecord(institutions.organizations) ?? {} : {}
  const findings = readFindings(justice)
  const findingsKnown = justice !== null && 'effects' in justice
  const personName = personNameResolver(labels, people ?? {})
  const personViews = readPeople(
    people ?? {},
    organizations,
    findings,
    findingsKnown,
    labels,
    personName,
  )

  const factions: FactionView[] = Object.entries(organizations)
    .sort(byNumericKey)
    .flatMap(([key, rawOrganization]) => {
      const organizationId = asCount(Number(key))
      const organization = asRecord(rawOrganization)
      if (organizationId === null || !organization) return []
      const offices = readOffices(organization, personName)
      const officeLabels = new Map(offices.flatMap((office) => {
        return office.officeId === null ? [] : [[office.officeId, office.officeName] as const]
      }))
      return [
        {
          organizationId,
          name: organizationLabel(labels, organizations, organizationId, organization.name),
          governance: readGovernance(organization.governance, officeLabels),
          members: readMembers(organization.members, personName),
          membersKnown: 'members' in organization,
          capacities: readCapacities(organization.capacities),
          capacitiesKnown: 'capacities' in organization,
          offices,
          officesKnown: 'offices' in organization,
          lifecycleMode: asString(organization.lifecycle_mode),
          dissolved: 'dissolved' in organization ? asFlag(organization.dissolved) : null,
          legitimacy: asCount(organization.legitimacy),
          cohesion: asCount(organization.cohesion),
          resilience: asCount(organization.resilience),
          history: asArray(organization.history).flatMap((entry) => {
            const text = asString(entry)
            return text === null ? [] : [text]
          }),
          raw: organization,
        },
      ]
    })

  return {
    factions,
    people: personViews,
    independents: personViews.filter((person) => person.affiliation === 'independent'),
    cases: readCases(justice, worldCases, organizations, findings, labels, personName, notes),
    orders: readOrders(justice, worldCases, organizations, labels, personName, notes),
    events: readInstitutionEvents(events),
    notes,
  }
}
