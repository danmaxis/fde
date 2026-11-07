import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import {
  focusSectionForEvent,
  readInstitutions,
  type InstitutionsView,
} from './institutions'
import { readEventView, resolveCausalParent } from './projections'
import type { ReplayLabels } from './replay'

/**
 * `fde15Fixture.json` is real runtime output: `{tick, world, events}` at tick 15
 * of `Scenario::fde15_laboratory` along the innocence path. It is read, never
 * edited. These tests assert the institutions projection against the wire
 * shapes the runtime actually wrote: three factions, a commander suspended by
 * custody and restored, an ended temporary service, one case through an
 * innocent finding and one issued/executed legal order.
 */
interface Fde15Fixture {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function loadFixture(): Fde15Fixture {
  const path = new URL('./fde15Fixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as Fde15Fixture
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function readWorld(): Record<string, unknown> {
  return clone(loadFixture().world)
}

const NO_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

function view(): InstitutionsView {
  const fixture = loadFixture()
  return readInstitutions(fixture.world, NO_LABELS, fixture.events)
}

function organization(world: Record<string, unknown>, id: number): Record<string, unknown> {
  const institutions = world.institutions as Record<string, unknown>
  const organizations = institutions.organizations as Record<string, Record<string, unknown>>
  const record = organizations[String(id)]
  if (!record) throw new Error(`organization ${id} missing from the fixture`)
  return record
}

function office(world: Record<string, unknown>, organizationId: number, index: number) {
  const offices = organization(world, organizationId).offices as Array<Record<string, unknown>>
  const record = offices[index]
  if (!record) throw new Error(`office ${index} missing from organization ${organizationId}`)
  return record
}

describe('factions', () => {
  it('projects the three recorded organizations with governance, members and capacities', () => {
    const factions = view().factions
    expect(factions.map((faction) => faction.name)).toEqual([
      'Generator Directorate',
      'Market Cooperative',
      'District Court',
    ])

    const directorate = factions[0]!
    expect(directorate.organizationId).toBe(1)
    expect(directorate.governance).toMatchObject({
      policy: 'hierarchical',
      officeId: 1,
      officeLabel: 'Commander',
      localLimit: null,
    })
    expect(directorate.members.map((member) => member.personId)).toEqual([1, 2])
    expect(directorate.members.every((member) => member.current === true)).toBe(true)
    expect(directorate.membersKnown).toBe(true)
    // The wire recorded an empty capacity list: known empty, not unknown.
    expect(directorate.capacities).toEqual([])
    expect(directorate.capacitiesKnown).toBe(true)

    const market = factions[1]!
    expect(market.governance?.policy).toBe('decentralized')
    expect(market.governance?.officeId).toBeNull()
    expect(market.governance?.localLimit).toBe(10)
    expect(market.capacities).toEqual([{ name: 'food_supply', value: 1 }])
    expect(market.members.map((member) => member.personId)).toEqual([3])

    const court = factions[2]!
    expect(court.capacities).toEqual([{ name: 'legal_staff', value: 1 }])
    expect(court.offices.map((entry) => entry.officeName)).toEqual(['Judge'])
  })

  it('groups people with no membership as independents, not as an empty faction', () => {
    expect(view().independents.map((person) => person.id)).toEqual([5, 6, 7, 8])
    expect(view().independents.every((person) => person.membershipId === null)).toBe(true)
  })

  it('keeps a missing membership field unknown instead of independent', () => {
    const world = readWorld()
    const people = world.people as Record<string, Record<string, unknown>>
    const relations = people['5']!.relations as Record<string, unknown>
    delete relations.membership

    const projected = readInstitutions(world, NO_LABELS, loadFixture().events)
    const person = projected.people.find((entry) => entry.id === 5)!
    expect(person.affiliation).toBe('unknown')
    expect(projected.independents.map((entry) => entry.id)).not.toContain(5)
  })

  it('keeps former members in the record with their leaving tick', () => {
    const world = readWorld()
    const members = organization(world, 1).members as Array<Record<string, unknown>>
    members[1]!.left = 12

    const directorate = readInstitutions(world, NO_LABELS, []).factions[0]!
    expect(directorate.members.map((member) => [member.personId, member.left])).toEqual([
      [1, null],
      [2, 12],
    ])
    expect(directorate.members[1]!.current).toBe(false)
  })
})

describe('offices and assignments', () => {
  it('names the active holder of the restored commander office', () => {
    const commander = view().factions[0]!.offices[0]!
    expect(commander.officeId).toBe(1)
    expect(commander.officeName).toBe('Commander')
    expect(commander.status).toBe('filled')
    expect(commander.activeHolders.map((assignment) => assignment.personId)).toEqual([1])

    const titular = commander.titular[0]!
    expect(titular.personLabel).toBe('Ana Silva')
    expect(titular.start).toBe(0)
    expect(titular.end).toBeNull()
    expect(titular.suspended).toBe(false)
    expect(titular.temporary).toBe(false)
    expect(titular.current).toBe(true)
    expect(titular.active).toBe(true)
    expect(commander.currentActing).toEqual([])
  })

  it('preserves the ended temporary service in history and out of the current acting list', () => {
    const commander = view().factions[0]!.offices[0]!
    // The wire keeps the ended acting entry in `acting` AND in `history`.
    expect(commander.acting.map((assignment) => assignment.personId)).toEqual([2])
    expect(commander.currentActing).toEqual([])

    expect(commander.history).toHaveLength(1)
    const ended = commander.history[0]!
    expect(ended.personId).toBe(2)
    expect(ended.start).toBe(11)
    expect(ended.end).toBe(14)
    expect(ended.endReason).toBe('temporary_service_ended')
    expect(ended.temporary).toBe(true)
    expect(ended.current).toBe(false)
    expect(ended.active).toBe(false)
  })

  it('shows a suspended titular as still titular, covered by a temporary holder', () => {
    const world = readWorld()
    const officeRecord = office(world, 1, 0)
    const titular = (officeRecord.titular as Array<Record<string, unknown>>)[0]!
    titular.suspended = true
    const acting = (officeRecord.acting as Array<Record<string, unknown>>)[0]!
    acting.end = null
    acting.end_reason = null

    const commander = readInstitutions(world, NO_LABELS, []).factions[0]!.offices[0]!
    expect(commander.status).toBe('covered_by_acting')
    expect(commander.currentTitular.map((entry) => entry.personId)).toEqual([1])
    expect(commander.suspendedTitular.map((entry) => entry.personId)).toEqual([1])
    expect(commander.activeHolders.map((entry) => entry.personId)).toEqual([2])
    // Suspension did not remove the titular record.
    expect(commander.titular[0]!.end).toBeNull()
    expect(commander.titular[0]!.suspended).toBe(true)
  })

  it('keeps a removed titular visible while a temporary holder remains active', () => {
    const world = readWorld()
    const officeRecord = office(world, 1, 0)
    const titular = (officeRecord.titular as Array<Record<string, unknown>>)[0]!
    titular.end = 13
    titular.end_reason = 'guilty_finding'
    const acting = (officeRecord.acting as Array<Record<string, unknown>>)[0]!
    acting.end = null
    acting.end_reason = null

    const commander = readInstitutions(world, NO_LABELS, []).factions[0]!.offices[0]!
    expect(commander.status).toBe('covered_by_acting')
    expect(commander.currentTitular).toEqual([])
    expect(commander.activeHolders.map((entry) => entry.personId)).toEqual([2])
    // History is never hidden: the ended titular stays in the recorded list.
    expect(commander.titular[0]!.end).toBe(13)
    expect(commander.titular[0]!.endReason).toBe('guilty_finding')
    expect(commander.titular[0]!.current).toBe(false)
  })

  it('reports an unrecorded suspension flag as unknown and refuses to claim an active holder', () => {
    const world = readWorld()
    const officeRecord = office(world, 1, 0)
    const titular = (officeRecord.titular as Array<Record<string, unknown>>)[0]!
    delete titular.suspended

    const commander = readInstitutions(world, NO_LABELS, []).factions[0]!.offices[0]!
    expect(commander.titular[0]!.suspended).toBeNull()
    expect(commander.titular[0]!.active).toBeNull()
    expect(commander.status).toBe('unknown')
    expect(commander.activeHolders).toEqual([])
  })

  it('does not claim a temporary holder whose suspension flag is unrecorded', () => {
    const world = readWorld()
    const officeRecord = office(world, 1, 0)
    const titular = (officeRecord.titular as Array<Record<string, unknown>>)[0]!
    titular.suspended = true
    const acting = (officeRecord.acting as Array<Record<string, unknown>>)[0]!
    acting.end = null
    acting.end_reason = null
    delete acting.suspended

    const commander = readInstitutions(world, NO_LABELS, []).factions[0]!.offices[0]!
    expect(commander.currentActing.map((entry) => entry.personId)).toEqual([2])
    expect(commander.activeHolders).toEqual([])
    expect(commander.status).toBe('unknown')
  })

  it('reports a suspended titular with no cover honestly', () => {
    const world = readWorld()
    const officeRecord = office(world, 1, 0)
    const titular = (officeRecord.titular as Array<Record<string, unknown>>)[0]!
    titular.suspended = true
    officeRecord.acting = []
    officeRecord.history = []

    const commander = readInstitutions(world, NO_LABELS, []).factions[0]!.offices[0]!
    expect(commander.status).toBe('titular_suspended_uncovered')
    expect(commander.activeHolders).toEqual([])
  })

  it('reports a vacant office when every recorded assignment ended', () => {
    const world = readWorld()
    const officeRecord = office(world, 1, 0)
    const titular = (officeRecord.titular as Array<Record<string, unknown>>)[0]!
    titular.end = 9
    titular.end_reason = 'removed'
    officeRecord.acting = []
    officeRecord.history = []

    const commander = readInstitutions(world, NO_LABELS, []).factions[0]!.offices[0]!
    expect(commander.status).toBe('vacant')
    expect(commander.activeHolders).toEqual([])
  })

  it('keeps an absent office list unknown instead of an empty office set', () => {
    const world = readWorld()
    delete organization(world, 1).offices

    const directorate = readInstitutions(world, NO_LABELS, []).factions[0]!
    expect(directorate.offices).toEqual([])
    expect(directorate.officesKnown).toBe(false)
  })
})

describe("people's life and legal status", () => {
  it('reads the restored commander as free with the recorded innocent finding', () => {
    const person = view().people.find((entry) => entry.id === 1)!
    expect(person.name).toBe('Ana Silva')
    expect(person.affiliation).toBe('affiliated')
    expect(person.membershipId).toBe(1)
    expect(person.membershipLabel).toBe('Generator Directorate')
    expect(person.life).toBe('alive')
    expect(person.legal.kind).toBe('free')
    expect(person.guilt).toBe('not_established')
    expect(person.findings).toEqual([
      { caseId: 'fde15-innocence', finding: 'innocent', tick: 13, subjectId: 1 },
    ])
  })

  it('renders custody as custody, never as guilt', () => {
    const world = readWorld()
    const people = world.people as Record<string, Record<string, unknown>>
    people['2']!.legal_status = { detained: { since: 11 } }

    const person = readInstitutions(world, NO_LABELS, []).people.find((entry) => entry.id === 2)!
    expect(person.legal.kind).toBe('detained')
    expect(person.legal.sinceTick).toBe(11)
    expect(person.legal.label).toBe('In custody since tick 11')
    // No case finding for this person was recorded, so guilt is unknown — not
    // established by custody and not silently cleared.
    expect(person.guilt).toBe('unknown')
    expect(person.findings).toEqual([])
  })

  it('keeps proven innocence alongside custody until the release is recorded', () => {
    const world = readWorld()
    const people = world.people as Record<string, Record<string, unknown>>
    people['1']!.legal_status = { detained: { since: 11 } }

    const person = readInstitutions(world, NO_LABELS, []).people.find((entry) => entry.id === 1)!
    expect(person.legal.kind).toBe('detained')
    expect(person.guilt).toBe('not_established')
    expect(person.findings.map((finding) => finding.finding)).toEqual(['innocent'])
  })

  it('reads a dead person and an unrecorded life as distinct states', () => {
    const world = readWorld()
    const people = world.people as Record<string, Record<string, unknown>>
    people['3']!.life = { dead: { at: 5 } }
    delete people['4']!.life

    const projected = readInstitutions(world, NO_LABELS, []).people
    expect(projected.find((entry) => entry.id === 3)!.life).toBe('dead')
    expect(projected.find((entry) => entry.id === 4)!.life).toBe('unknown')
  })

  it('reads an unrecorded legal status as unknown, not free', () => {
    const world = readWorld()
    const people = world.people as Record<string, Record<string, unknown>>
    delete people['4']!.legal_status

    const person = readInstitutions(world, NO_LABELS, []).people.find((entry) => entry.id === 4)!
    expect(person.legal.kind).toBe('unknown')
    expect(person.legal.label).toBe('Unknown legal status')
  })

  it('uses the name recorded in the World when the export supplies no label', () => {
    const world = readWorld()
    const people = world.people as Record<string, Record<string, unknown>>
    people['3']!.name = 'Market Steward'

    const projected = readInstitutions(world, NO_LABELS, [])
    expect(projected.people.find((entry) => entry.id === 3)!.name).toBe('Market Steward')
    expect(projected.factions[1]!.members[0]!.personLabel).toBe('Market Steward')
    // The fixture's Supreme Court order target uses the same resolver.
    expect(projected.people.find((entry) => entry.id === 1)!.name).toBe('Ana Silva')
  })
})

describe('cases', () => {
  it('projects stage, allegation, outcome and subject of the recorded case', () => {
    const cases = view().cases
    expect(cases.map((entry) => entry.id)).toEqual(['fde15-innocence'])

    const legalCase = cases[0]!
    expect(legalCase.stage).toBe('acquitted')
    expect(legalCase.stageSince).toBe(13)
    expect(legalCase.opened).toBe(12)
    expect(legalCase.allegation).toBe('fde15-innocence')
    expect(legalCase.outcome).toBe('innocent')
    expect(legalCase.subjectId).toBe(1)
    expect(legalCase.subjectLabel).toBe('Ana Silva')
    expect(legalCase.jurisdiction).toBe('district')
    expect(legalCase.findings).toEqual([
      { caseId: 'fde15-innocence', finding: 'innocent', tick: 13, subjectId: 1 },
    ])
  })

  it('keeps every filing and the recorded evidence verbatim', () => {
    const legalCase = view().cases[0]!
    expect(legalCase.filings.map((filing) => filing.stage)).toEqual([
      'reported',
      'investigating',
      'accused',
      'hearing',
      'acquitted',
    ])
    expect(legalCase.filings[4]!.note).toBe('finding')
    expect(legalCase.filings[4]!.tick).toBe(13)
    // A case filing names a justice authority (organization), not a person.
    expect(legalCase.filings[0]!.authorityLabel).toBe('District Court')
    expect(legalCase.evidence).toEqual([
      {
        id: 'host-record-1',
        origin: 'host-record',
        polarity: 'inculpatory',
        reliability: 90,
        admissible: true,
        accessible: true,
        tick: 12,
        allegation: 'fde15-innocence',
      },
    ])
  })

  it('links the associated office from the case office record', () => {
    const legalCase = view().cases[0]!
    expect(legalCase.offices).toHaveLength(1)
    const link = legalCase.offices[0]!
    expect(link.organizationId).toBe(1)
    expect(link.organizationLabel).toBe('Generator Directorate')
    expect(link.officeId).toBe(1)
    expect(link.officeName).toBe('Commander')
    expect(link.personId).toBe(1)
    expect(link.personLabel).toBe('Ana Silva')
    expect(link.state).toBe('restored')
    expect(link.associatedAt).toBe(12)
    expect(link.restoration).toMatchObject({
      at: 14,
      kind: 'initial_innocence',
      inputId: 'release',
      replacementStartedPersonId: null,
    })
  })

  it('keeps a missing case outcome and stage unknown rather than empty', () => {
    const world = readWorld()
    const justice = world.justice as Record<string, unknown>
    const cases = justice.cases as Record<string, Record<string, unknown>>
    delete cases['fde15-innocence']!.outcome
    delete cases['fde15-innocence']!.stage

    const legalCase = readInstitutions(world, NO_LABELS, []).cases[0]!
    expect(legalCase.outcome).toBeNull()
    expect(legalCase.stage).toBeNull()
  })
})

describe('legal orders', () => {
  it('projects issuer, target, action, jurisdiction and execution state', () => {
    const orders = view().orders
    expect(orders).toHaveLength(1)

    const order = orders[0]!
    expect(order.id).toBe(1)
    expect(order.action).toBe('custody')
    expect(order.issuerId).toBe(3)
    expect(order.issuerLabel).toBe('District Court')
    expect(order.targetId).toBe(1)
    expect(order.targetLabel).toBe('Ana Silva')
    expect(order.executorLabel).toBe('District Court')
    expect(order.jurisdiction).toBe('district')
    expect(order.issued).toBe(9)
    expect(order.executedAt).toBe(11)
    expect(order.executionState).toBe('executed')
    expect(order.virtualOnly).toBe(false)
    expect(order.executionInputIds).toEqual(['justice:execute_order:custody-execution:11'])
  })

  it('keeps an unrecorded execution flag unknown, not executed and not refused', () => {
    const world = readWorld()
    const justice = world.justice as Record<string, unknown>
    const orders = justice.orders as Array<Record<string, unknown>>
    delete orders[0]!.executed

    const order = readInstitutions(world, NO_LABELS, []).orders[0]!
    expect(order.executed).toBeNull()
    expect(order.executionState).toBe('unknown')
  })

  it('reads a recorded unexecuted order as not executed', () => {
    const world = readWorld()
    const justice = world.justice as Record<string, unknown>
    const orders = justice.orders as Array<Record<string, unknown>>
    orders[0]!.executed = false
    orders[0]!.executed_at = null

    const order = readInstitutions(world, NO_LABELS, []).orders[0]!
    expect(order.executionState).toBe('not_executed')
    expect(order.executedAt).toBeNull()
  })
})

describe('institution events and the existing causal flow', () => {
  it('selects the recorded justice and command events that changed institutional state', () => {
    const ids = view().events.map((entry) => entry.event.id)
    // Justice rule event and the host commands that issued, executed, filed and
    // released state.
    expect(ids).toContain(284)
    expect(ids).toContain(205)
    expect(ids).toContain(232)
    expect(ids).toContain(292)
    expect(ids).toContain(325)
    expect(ids).toContain(350)
    expect(ids).toContain(351)
    // Scheduling the execution changed no recorded institutional field.
    expect(ids).not.toContain(233)
    expect(view().events.find((entry) => entry.event.id === 284)!.scheduledJustice).toBe(true)
  })

  it('reuses resolveCausalParent against the full event set', () => {
    const fixture = loadFixture()
    const events = readInstitutions(fixture.world, NO_LABELS, fixture.events).events

    const applied = events.find((entry) => entry.event.id === 284)!.event
    expect(applied.causedBy).toEqual([233])
    // The parent is outside this panel's selection but present in the window.
    expect(resolveCausalParent(fixture.events, 233).status).toBe('external')
    expect(resolveCausalParent(fixture.events, 999_999).status).toBe('missing')
  })

  it('maps an event to the existing inspector section it actually changed', () => {
    const sections = Object.keys(loadFixture().world)
    const event = (id: number) => view().events.find((entry) => entry.event.id === id)!.event

    expect(focusSectionForEvent(event(205), sections)).toBe('justice')
    expect(focusSectionForEvent(event(284), sections)).toBe('institutions')
    expect(focusSectionForEvent(event(351), sections)).toBe('institutions')
    expect(focusSectionForEvent(event(292), sections)).toBe('justice')

    const production = readEventView({
      id: 1,
      kind: 'production_completed',
      rule_id: 'world.production.v1',
      tick: 1,
      inputs: {},
      caused_by: [],
      effects: [],
    })!
    expect(focusSectionForEvent(production, sections)).toBe('production_journal')
    expect(focusSectionForEvent(event(205), [])).toBeNull()
  })
})

describe('unknown and empty are distinct', () => {
  it('degrades to known-empty views with a note when the world is unreadable', () => {
    const projected = readInstitutions(null)
    expect(projected.factions).toEqual([])
    expect(projected.people).toEqual([])
    expect(projected.cases).toEqual([])
    expect(projected.orders).toEqual([])
    expect(projected.notes.join(' ')).toMatch(/world snapshot/i)
  })

  it('notes a world without institutions instead of claiming empty factions', () => {
    const world = readWorld()
    delete world.institutions
    const projected = readInstitutions(world, NO_LABELS, loadFixture().events)
    expect(projected.factions).toEqual([])
    expect(projected.notes.join(' ')).toMatch(/institutions/i)
  })

  it('notes a world without justice instead of claiming empty cases', () => {
    const world = readWorld()
    delete world.justice
    const projected = readInstitutions(world, NO_LABELS, [])
    expect(projected.cases).toEqual([])
    expect(projected.orders).toEqual([])
    expect(projected.notes.join(' ')).toMatch(/justice/i)
  })

  it('projects without mutating the snapshot', () => {
    const world = readWorld()
    const before = JSON.stringify(world)
    readInstitutions(world, NO_LABELS, loadFixture().events)
    expect(JSON.stringify(world)).toBe(before)
  })
})
