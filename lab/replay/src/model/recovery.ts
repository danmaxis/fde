/**
 * Read-only projection of debts and their recovery over a recorded snapshot.
 *
 * Debts, acts without legal authority (takings, injuries, bondage), robberies
 * and what was returned come from the serialized `World`; the collector's
 * withheld turns and a lender's strain come from the recorded
 * `regime_recovery` events. Nothing is decided here: a world without the
 * journal is "not recorded", which is distinct from a recorded empty list, and
 * a row that cannot be read is counted as skipped, never filled in.
 */

export interface Party { readonly kind: 'person' | 'organization'; readonly id: number }

export interface DebtView {
  readonly id: number
  readonly kind: string
  readonly status: string
  readonly debtor: Party
  readonly creditor: Party
  readonly resource: number
  readonly principal: number
  readonly owedPrincipal: number
  readonly owedInterest: number
  readonly createdAt: number | null
  readonly dueAt: number
  /** Ticks past the due tick for an open debt; null once it is closed. */
  readonly lateTicks: number | null
  readonly ratePpm: number | null
  readonly compound: boolean
  /** Why the debt exists, as recorded; null when the record does not say. */
  readonly cause: string | null
  /** The servitude the debt is worked off under; null when there is none. */
  readonly servitude: ServitudeView | null
  /** Relatives of the debtor on record as held over this debt. */
  readonly hostages: readonly HostageView[]
}

export interface HostageView { readonly person: number; readonly hand: number; readonly since: number }

export interface ServitudeView {
  /** False when the debtor entered on their own; true under a court order. */
  readonly forced: boolean
  readonly employer: number
  readonly since: number
  readonly until: number
  readonly order: number | null
  /** A hostage serving in the debtor's place; null when the debtor serves. */
  readonly servant: number | null
  /** No terms: the debt keeps growing and no term ends it. */
  readonly unending: boolean
  /** The tick the servant fled at, while they are away; null otherwise. */
  readonly fledAt: number | null
}

export type OffenceAct = 'taking' | 'injury' | 'bondage' | 'killing' | 'hostage'
export interface OffenceView {
  readonly sequence: number
  readonly tick: number
  readonly act: OffenceAct
  readonly hand: number
  readonly offender: Party
  readonly victim: Party | null
  readonly obligation: number | null
  readonly resource: number | null
  readonly taken: number
  readonly healsAt: number | null
  readonly boundTo: number | null
}

export interface RobberyView {
  readonly sequence: number
  readonly tick: number
  readonly robber: number
  readonly victim: Party
  readonly from: number
  readonly to: number
  readonly resource: number
  readonly taken: number
  readonly returned: number
  readonly outstanding: number
}

export interface CollectorTurnView {
  readonly eventId: number | null
  readonly tick: number
  readonly profile: string
  readonly collector: number
  readonly stance: string
  /** Debts with a step due that turn; null when the event does not say. */
  readonly debts: number | null
  readonly turns: number
  readonly replacedBy: number | null
  readonly noSuccessor: boolean
}

export interface StrainView {
  readonly eventId: number | null
  readonly tick: number
  readonly lender: string
  readonly advanceTicks: number
}

/** Somebody on record as held over a debt that is still open. */
export interface HeldView {
  readonly person: number
  readonly debtor: number | null
  readonly obligation: number
  readonly since: number
  /** Merely held, working the debt off on terms, or put to work by force. */
  readonly state: 'held' | 'serving' | 'forced'
  readonly employer: number | null
}

export type CustodyWhat = 'abducted' | 'offered' | 'pressed' | 'sentenced' | 'indentured' | 'served' | 'discharged' | 'expired' | 'left' | 'fled' | 'recaptured' | 'freed'
/** One recorded act of a court in a case, as the event states it. */
export interface CaseActView {
  readonly eventId: number | null
  readonly tick: number
  readonly caseId: string
  /** The act as recorded: opened, convicted, unexecuted, lapsed, resisted, escaped, ... */
  readonly act: string
  /** The person tried. */
  readonly person: number
  readonly obligation: number | null
  /** The guard attacked, taken along or let go, where the act names one. */
  readonly guard: number | null
  /** Whoever a fight was with. */
  readonly against: number | null
  /** Why, where the act records it: how a hostage came free, what revoked a parole. */
  readonly why: string | null
  /** What work inside earned and how much of it went to the debt, in scaled units. */
  readonly wage: number | null
  readonly paid: number | null
  /** The ticks left to serve when a parole was revoked. */
  readonly rest: number | null
  /** What was smuggled in: a tool, a weapon. */
  readonly kind: string | null
  /** A fight that killed. */
  readonly killed: boolean
  /** Whoever did it to them, or was handed something by them. */
  readonly by: number | null
  readonly to: number | null
  /** How much was carried off or found, in scaled units, and until when somebody is isolated. */
  readonly amount: number | null
  readonly until: number | null
}
/** Somebody who fled a servitude or escaped custody and has not been brought back. */
export interface AtLargeView {
  readonly person: number
  readonly since: number
  readonly from: 'servitude' | 'custody'
  readonly caseId: string | null
  readonly obligation: number | null
}
/** A shipment a declared route lost, with the draw that decided it. */
export interface LostShipmentView {
  readonly eventId: number | null
  readonly tick: number
  readonly shipment: number
  readonly lossPpm: number
  readonly draw: number
}
/** An order its executor would not carry out, as the event states it. */
export interface RefusedView {
  readonly eventId: number | null
  readonly tick: number
  readonly obligation: number
  readonly debtor: number
  /** The kind of order, as recorded. */
  readonly order: string
  /** Organizations that refused it, in the order they were asked. */
  readonly refusedBy: readonly number[]
  /** Organizations passed over because nobody of them was alive, free and unhurt; absent when none. */
  readonly nobodyAt?: readonly number[]
  /** The organization appointed instead; `null` when the order stands unexecuted. */
  readonly executor: number | null
}
/** One recorded step of a servitude or a holding, as the event states it. */
export interface CustodyView {
  readonly eventId: number | null
  readonly tick: number
  readonly what: CustodyWhat
  readonly obligation: number
  readonly person: number
  /** True when `person` is a hostage, false when the debtor. */
  readonly hostage: boolean
  readonly employer: number | null
  readonly terms: string | null
  readonly order: number | null
  readonly until: number | null
  /** Paid for `served` and `left`, written off for `discharged`. */
  readonly amount: number | null
  readonly offence: number | null
  /** Ticks a fugitive was away, for `recaptured`. */
  readonly away: number | null
}

export interface RecoveryView {
  /** Whether the snapshot carries the obligation journal at all. */
  readonly recorded: boolean
  readonly tick: number | null
  readonly debts: readonly DebtView[]
  readonly offences: readonly OffenceView[]
  readonly robberies: readonly RobberyView[]
  readonly collector: readonly CollectorTurnView[]
  readonly strain: readonly StrainView[]
  /** Who is held now, from the debts and offences of the snapshot. */
  readonly held: readonly HeldView[]
  /** Servitude and hostage steps the recorded events state, in order. */
  readonly custody: readonly CustodyView[]
  /** Orders an executor refused, in order. */
  readonly refused: readonly RefusedView[]
  /** What courts did in their cases, in order. */
  readonly cases: readonly CaseActView[]
  /** Who is away from a servitude or a custody now. */
  readonly atLarge: readonly AtLargeView[]
  /** Shipments lost on a declared route, in order. */
  readonly lostShipments: readonly LostShipmentView[]
  /** World rows that could not be read. */
  readonly skipped: number
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : null
}
function list(value: unknown): unknown[] { return Array.isArray(value) ? value : [] }
function count(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null
}
function party(value: unknown): Party | null {
  const row = record(value)
  const id = count(row?.id)
  return row !== null && id !== null && (row.kind === 'person' || row.kind === 'organization') ? { kind: row.kind, id } : null
}

const CLOSED = new Set(['settled', 'written_off'])
const CUSTODY: readonly CustodyWhat[] = ['abducted', 'indentured', 'offered', 'pressed', 'sentenced', 'served', 'discharged', 'expired', 'left', 'fled', 'recaptured']

/** `null` for no servitude; `undefined` when the record cannot be read. */
function servitude(value: unknown): ServitudeView | null | undefined {
  if (value === undefined || value === null) return null
  const row = record(value)
  const employer = count(row?.employer)
  const since = count(row?.since)
  const until = count(row?.until)
  if (row === null || typeof row.forced !== 'boolean' || employer === null || since === null || until === null) return undefined
  return { forced: row.forced, employer, since, until, order: count(row.order), servant: count(row.servant), unending: row.unending === true, fledAt: count(row.fled_at) }
}

function debt(value: unknown, tick: number | null): DebtView | null {
  const row = record(value)
  const terms = record(row?.terms)
  if (row === null || terms === null) return null
  const id = count(row.id)
  const debtor = party(row.debtor_owner)
  const creditor = party(row.creditor_owner)
  const resource = count(terms.resource)
  const principal = count(terms.principal)
  const dueAt = count(terms.due_at)
  const owedPrincipal = count(row.principal_outstanding)
  const owedInterest = count(row.interest_outstanding)
  if (id === null || debtor === null || creditor === null || resource === null || principal === null || dueAt === null ||
    owedPrincipal === null || owedInterest === null || typeof terms.kind !== 'string' || typeof row.status !== 'string') return null
  const closed = CLOSED.has(row.status)
  const served = servitude(row.servitude)
  if (served === undefined) return null
  return {
    id, kind: terms.kind, status: row.status, debtor, creditor, resource, principal, owedPrincipal, owedInterest,
    createdAt: count(row.created_at), dueAt,
    lateTicks: closed || tick === null ? null : Math.max(0, tick - dueAt),
    ratePpm: count(record(terms.interest)?.rate_ppm),
    compound: record(terms.arrears)?.compound === true,
    cause: typeof terms.cause === 'string' ? terms.cause : null,
    servitude: served,
    hostages: list(row.hostages).flatMap((value) => {
      const held = record(value)
      const person = count(held?.person)
      const hand = count(held?.hand)
      const since = count(held?.since)
      return person === null || hand === null || since === null ? [] : [{ person, hand, since }]
    }),
  }
}

function offence(value: unknown): OffenceView | null {
  const row = record(value)
  if (row === null) return null
  const sequence = count(row.sequence)
  const tick = count(row.tick)
  const hand = count(row.hand)
  const offender = party(row.offender)
  const taken = count(row.taken)
  if (sequence === null || tick === null || hand === null || offender === null || taken === null) return null
  const healsAt = count(record(row.injury)?.heals_at)
  const boundTo = count(row.bound_to)
  return {
    sequence, tick, hand, offender, taken, healsAt, boundTo,
    act: row.held === true ? 'hostage' : row.killed === true ? 'killing' : healsAt !== null ? 'injury' : boundTo !== null ? 'bondage' : 'taking',
    victim: party(row.victim), obligation: count(row.obligation), resource: count(row.resource),
  }
}

function robbery(value: unknown, returned: ReadonlyMap<number, number>): RobberyView | null {
  const row = record(value)
  const input = record(row?.input)
  if (row === null || input === null) return null
  const sequence = count(row.sequence)
  const tick = count(row.tick)
  const victim = party(row.victim)
  const taken = count(row.taken)
  const robber = count(input.robber)
  const from = count(input.from)
  const to = count(input.to)
  const resource = count(input.resource)
  if (sequence === null || tick === null || victim === null || taken === null || robber === null || from === null ||
    to === null || resource === null) return null
  const back = returned.get(sequence) ?? 0
  return { sequence, tick, robber, victim, from, to, resource, taken, returned: back, outstanding: Math.max(0, taken - back) }
}

/**
 * `regimeState` is the snapshot's `scenario.regime_state` where the server
 * gives it: who escaped custody is then read from its saved custody records
 * and not from the events, which only reach back as far as their window.
 */
export function readRecovery(world: unknown, events: readonly unknown[] | null | undefined, regimeState?: unknown): RecoveryView {
  const root = record(world)
  const journal = record(root?.obligation_journal)
  const tick = count(root?.tick)
  let skipped = 0
  const keep = <T>(rows: unknown[], read: (row: unknown) => T | null): T[] => {
    const out: T[] = []
    for (const row of rows) {
      const view = read(row)
      if (view === null) skipped += 1
      else out.push(view)
    }
    return out
  }
  const debts = keep(list(journal?.obligations), (row) => debt(row, tick))
  const offences = keep(list(journal?.offences), offence)
  const robbed = record(root?.robbery_journal)
  const returned = new Map<number, number>()
  for (const row of list(robbed?.restitutions)) {
    const entry = record(row)
    const sequence = count(record(entry?.input)?.robbery)
    const amount = count(entry?.returned)
    if (sequence === null || amount === null) { skipped += 1; continue }
    returned.set(sequence, (returned.get(sequence) ?? 0) + amount)
  }
  const robberies = keep(list(robbed?.receipts), (row) => robbery(row, returned))

  const collector: CollectorTurnView[] = []
  const strain: StrainView[] = []
  const held: HeldView[] = []
  for (const row of debts) {
    if (CLOSED.has(row.status)) continue
    for (const hostage of row.hostages) {
      const serving = row.servitude !== null && row.servitude.servant === hostage.person
      const bond = [...offences].reverse().find((act) => act.act === 'bondage' && act.obligation === row.id &&
        act.tick >= hostage.since && act.victim?.kind === 'person' && act.victim.id === hostage.person)
      held.push({
        person: hostage.person, debtor: row.debtor.kind === 'person' ? row.debtor.id : null, obligation: row.id,
        since: hostage.since, state: serving ? 'serving' : bond !== undefined ? 'forced' : 'held',
        employer: serving ? row.servitude.employer : bond?.boundTo ?? null,
      })
    }
  }
  const custody: CustodyView[] = []
  const refused: RefusedView[] = []
  const cases: CaseActView[] = []
  const lostShipments: LostShipmentView[] = []
  for (const value of Array.isArray(events) ? events : []) {
    const event = record(value)
    const inputs = record(event?.inputs)
    const at = count(event?.tick)
    if (event === null || inputs === null || at === null) continue
    const eventId = count(event.id)
    if (event.kind === 'contract_shipment_lost') {
      const shipment = count(inputs.shipment)
      const lossPpm = count(inputs.loss_ppm)
      const draw = count(inputs.draw)
      if (shipment === null || lossPpm === null || draw === null) skipped += 1
      else lostShipments.push({ eventId, tick: at, shipment, lossPpm, draw })
      continue
    }
    const courts = event.kind === 'regime_recovery' ? ['prosecuted', 'flight'] : event.kind === 'regime_offences' ? ['prosecuted'] : []
    for (const name of courts) {
      for (const entry of list(inputs[name])) {
        const row = record(entry)
        const person = count(row?.debtor) ?? count(row?.offender)
        if (row === null || person === null || typeof row.case !== 'string' || typeof row.act !== 'string') { skipped += 1; continue }
        cases.push({ eventId, tick: count(row.tick) ?? at, caseId: row.case, act: row.act, person, obligation: count(row.obligation), guard: count(row.guard),
          against: count(row.against), why: typeof row.why === 'string' ? row.why : null, wage: count(row.wage), paid: count(row.paid), rest: count(row.rest),
          kind: typeof row.kind === 'string' ? row.kind : null, killed: row.killed === true, by: count(row.by), to: count(row.to),
          amount: count(row.amount), until: count(row.until) })
      }
    }
    const names: readonly CustodyWhat[] = event.kind === 'regime_recovery' ? CUSTODY : event.kind === 'regime_offences' ? ['freed'] : []
    for (const what of names) {
      for (const entry of list(inputs[what])) {
        const row = record(entry)
        const obligation = count(row?.obligation)
        const other = count(row?.hostage) ?? count(row?.servant)
        const person = other ?? count(row?.debtor)
        if (row === null || obligation === null || person === null) { skipped += 1; continue }
        custody.push({
          eventId, tick: count(row.tick) ?? at, what, obligation, person, hostage: other !== null,
          employer: count(row.employer), terms: typeof row.terms === 'string' ? row.terms : null,
          order: count(row.order), until: count(row.until),
          amount: what === 'served' ? count(row.taken) : what === 'discharged' ? count(row.written_off) : what === 'expired' ? count(row.owed) : what === 'left' ? count(row.paid) : null,
          offence: count(row.offence), away: what === 'recaptured' ? count(row.away) : null,
        })
      }
    }
    if (event.kind !== 'regime_recovery') continue
    for (const entry of list(inputs.refused)) {
      const row = record(entry)
      const obligation = count(row?.obligation)
      const debtor = count(row?.debtor)
      const by = list(row?.refused_by).map(count)
      const nobody = list(row?.nobody_at).map(count)
      if (row === null || obligation === null || debtor === null || typeof row.order !== 'string' ||
        by.length + nobody.length === 0 || by.some((id) => id === null) || nobody.some((id) => id === null)) { skipped += 1; continue }
      refused.push({
        eventId, tick: count(row.tick) ?? at, obligation, debtor, order: row.order,
        refusedBy: by as number[], executor: count(row.executor),
        ...(nobody.length > 0 ? { nobodyAt: nobody as number[] } : {}),
      })
    }
    const advance = count(inputs.advance_ticks)
    if (advance !== null && advance > 0 && typeof inputs.lender === 'string')
      strain.push({ eventId, tick: at, lender: inputs.lender, advanceTicks: advance })
    const withheld = record(inputs.withheld)
    const who = count(withheld?.collector)
    const turns = count(withheld?.turns)
    if (withheld === null || who === null || turns === null || typeof inputs.profile !== 'string' ||
      typeof withheld.stance !== 'string') continue
    collector.push({
      eventId, tick: at, profile: inputs.profile, collector: who, stance: withheld.stance,
      debts: count(withheld.debts), turns,
      replacedBy: count(record(inputs.dismissed)?.replaced_by),
      noSuccessor: withheld.no_successor === true,
    })
  }
  // Out of a custody and not brought back since, then away from a servitude.
  const out = new Map<string, CaseActView | null>()
  for (const row of cases) {
    if (row.act === 'escaped') out.set(row.caseId, row)
    else if (['recaptured', 'released', 'walked_free', 'closed', 'lapsed', 'lapsed_unproven'].includes(row.act)) out.set(row.caseId, null)
  }
  const atLarge: AtLargeView[] = []
  const saved = record(record(regimeState)?.custody)
  if (saved === null) {
    for (const row of out.values())
      if (row !== null) atLarge.push({ person: row.person, since: row.tick, from: 'custody', caseId: row.caseId, obligation: row.obligation })
  } else {
    const legal = record(record(root?.justice)?.cases)
    for (const [caseId, value] of Object.entries(saved)) {
      const kept = record(value)
      if (kept === null) { skipped += 1; continue }
      const since = count(kept.escaped_at)
      if (since === null) continue
      const person = count(record(legal?.[caseId])?.subject)
      if (person === null) { skipped += 1; continue }
      // The debt of the sentence the custody goes back to, where there is one.
      const debt = /(?:^|:)debt:(\d+)/.exec(caseId)
      atLarge.push({ person, since, from: 'custody', caseId, obligation: debt === null ? null : Number(debt[1]) })
    }
    atLarge.sort((a, b) => a.since - b.since)
  }
  for (const row of debts) {
    if (CLOSED.has(row.status) || row.servitude === null || row.servitude.fledAt === null) continue
    const person = row.servitude.servant ?? (row.debtor.kind === 'person' ? row.debtor.id : null)
    if (person !== null) atLarge.push({ person, since: row.servitude.fledAt, from: 'servitude', caseId: null, obligation: row.id })
  }
  return { recorded: journal !== null, tick, debts, offences, robberies, collector, strain, held, custody, refused, cases, atLarge, lostShipments, skipped }
}
