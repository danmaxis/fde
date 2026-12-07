import { describe, expect, it } from 'vitest'

import { parseReplayDocument, type Frame, type ReplayDocument } from './replay'
import {
  buildTrends,
  describeBottleneck,
  readAccounts,
  readAssessment,
  readContractStatus,
  readCustodyState,
  readEvidence,
  readOffices,
  readOverview,
  readPeople,
  readShipments,
  selectFrame,
  stepFrameIndex, readContracts,
} from './projections'
import { clone, createFixture } from './testFixture'

function document(): ReplayDocument {
  const parsed = parseReplayDocument(createFixture())
  if (!parsed.ok) throw new Error(parsed.errors.join('; '))
  return parsed.document
}

function frameAt(index: number): Frame {
  return document().frames[index]!
}

describe('frame selection', () => {
  it('selects frames by stable identity, not by tick value', () => {
    const replay = document()
    const first = selectFrame(replay, 1)
    const second = selectFrame(replay, 2)
    expect(first.frame.id).toBe('frame-0001')
    expect(second.frame.id).toBe('frame-0002')
    expect(first.frame.tick).toBe(second.frame.tick)
    expect(first.position).toBe(2)
    expect(second.position).toBe(3)
    expect(first.total).toBe(4)
  })

  it('clamps out-of-range positions instead of returning undefined', () => {
    const replay = document()
    expect(selectFrame(replay, -5).position).toBe(1)
    expect(selectFrame(replay, 99).position).toBe(4)
    expect(selectFrame(replay, 1.7).position).toBe(2)
    expect(selectFrame(replay, Number.NaN).position).toBe(1)
  })

  it('steps forward and backward without skipping duplicate ticks', () => {
    expect(stepFrameIndex(0, 1, 4)).toBe(1)
    expect(stepFrameIndex(1, 1, 4)).toBe(2)
    expect(stepFrameIndex(0, -1, 4)).toBe(0)
    expect(stepFrameIndex(3, 1, 4)).toBe(3)
    expect(stepFrameIndex(2, 5, 4)).toBe(3)
  })

  it('reports first/last flags for disabling navigation controls', () => {
    expect(selectFrame(document(), 0).isFirst).toBe(true)
    expect(selectFrame(document(), 3).isLast).toBe(true)
    expect(selectFrame(document(), 1).isFirst).toBe(false)
    expect(selectFrame(document(), 1).isLast).toBe(false)
  })
})

describe('accounts projection', () => {
  it('lists every exported account with all four buckets from quantity_scale', () => {
    const accounts = readAccounts(frameAt(1), document())
    const depot = accounts.find((account) => account.id === 2)
    expect(depot).toBeDefined()
    expect(depot!.label).toBe('Guard depot')
    const fuel = depot!.resources.find((entry) => entry.resourceId === 2)
    expect(fuel).toBeDefined()
    expect(fuel!.balance.available).toEqual({ kind: 'known', scaled: 4_500 })
    expect(fuel!.balance.reserved).toEqual({ kind: 'known', scaled: 1_000 })
    expect(fuel!.balance.inTransit).toEqual({ kind: 'known', scaled: 500 })
    expect(fuel!.balance.inaccessible).toEqual({ kind: 'known', scaled: 0 })
    expect(fuel!.balance.total).toEqual({ kind: 'known', scaled: 6_000 })
  })

  it('never counts reserved stock as available patrol fuel', () => {
    const overview = readOverview(document(), frameAt(1))
    expect(overview.depotFuel.available).toEqual({ kind: 'known', scaled: 4_500 })
    expect(overview.depotFuel.reserved).toEqual({ kind: 'known', scaled: 1_000 })
    expect(overview.depotFuel.total).toEqual({ kind: 'known', scaled: 6_000 })
  })

  it('marks an account without the resource as missing, not as zero', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const world = frames[1]!.world as Record<string, unknown>
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    accounts['2']!.balances = {}
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const overview = readOverview(replay.document, replay.document.frames[1]!)
    expect(overview.depotFuel.available.kind).toBe('unknown')
    expect(overview.depotFuel.total.kind).toBe('unknown')
  })

  it('labels owners and keeps independence distinct from affiliation', () => {
    const accounts = readAccounts(frameAt(1), document())
    const independent = accounts.find((account) => account.id === 5)
    expect(independent!.ownerKind).toBe('person')
    expect(independent!.ownerLabel).toBe('Independent worker')
    expect(independent!.affiliation).toBe('independent')

    const payroll = accounts.find((account) => account.id === 4)
    expect(payroll!.ownerKind).toBe('organization')
    expect(payroll!.affiliation).toBe('affiliated')
    expect(payroll!.ownerLabel).toBe('Fuel supplier')
  })

  it('survives a bad snapshot without throwing', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    frames[1]!.world = 'not-a-world'
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const accounts = readAccounts(replay.document.frames[1]!, replay.document)
    expect(accounts).toEqual([])
    const overview = readOverview(replay.document, replay.document.frames[1]!)
    expect(overview.depotFuel.available.kind).toBe('unknown')
    expect(overview.peopleCount.kind).toBe('unknown')
  })
})

describe('people projection', () => {
  it('keeps independent people visually distinct from affiliated members', () => {
    const people = readPeople(frameAt(1), document())
    const independent = people.find((person) => person.id === 40)
    expect(independent!.affiliation).toBe('independent')
    expect(independent!.organizationLabel).toBeNull()

    const director = people.find((person) => person.id === 20)
    expect(director!.affiliation).toBe('affiliated')
    expect(director!.organizationId).toBe(2)
    expect(director!.organizationLabel).toBe('Fuel supplier')
  })

  it('reports custody as custody, never as guilt', () => {
    const custody = readCustodyState(frameAt(2), document())
    const director = custody.find((entry) => entry.personId === 20)
    expect(director).toBeDefined()
    expect(director!.legalStatus).toBe('detained')
    expect(director!.guilt).toBe('not_established')
    expect(director!.label).toBe('In custody since tick 5')
    expect(director!.sinceTick).toBe(5)
  })

  it('distinguishes conviction from custody in the export', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const world = frames[2]!.world as Record<string, unknown>
    const people = world.people as Record<string, Record<string, unknown>>
    people['20']!.legal_status = { convicted: { at: 6 } }
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const entry = readCustodyState(replay.document.frames[2]!, replay.document).find(
      (item) => item.personId === 20,
    )
    expect(entry!.legalStatus).toBe('convicted')
    expect(entry!.guilt).toBe('established')
  })

  it('reads needs and life state without inventing values', () => {
    const people = readPeople(frameAt(1), document())
    const independent = people.find((person) => person.id === 40)!
    expect(independent.needs.find((need) => need.key === 'satiety')!.value).toBe(60)
    expect(independent.life).toBe('alive')
    expect(independent.activity).toBeNull()
  })
})

describe('office projection', () => {
  it('shows titular suspension and temporary acting cover', () => {
    const offices = readOffices(frameAt(2), document())
    const office = offices.find((entry) => entry.officeName === 'Supplier director')!
    expect(office.organizationLabel).toBe('Fuel supplier')
    const titular = office.titular[0]!
    expect(titular.personLabel).toBe('Supplier director')
    expect(titular.suspended).toBe(true)
    expect(titular.temporary).toBe(false)
    expect(titular.custody).toBe(true)
    const acting = office.acting[0]!
    expect(acting.personLabel).toBe('Acting deputy')
    expect(acting.temporary).toBe(true)
    expect(office.status).toBe('covered_by_acting')
  })

  it('reports a vacant office honestly when nobody covers it', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const world = frames[2]!.world as Record<string, unknown>
    const institutions = world.institutions as Record<string, unknown>
    const organizations = institutions.organizations as Record<string, Record<string, unknown>>
    const office = (organizations['2']!.offices as Array<Record<string, unknown>>)[0]!
    office.acting = []
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const officeView = readOffices(replay.document.frames[2]!, replay.document).find(
      (entry) => entry.officeName === 'Supplier director',
    )!
    expect(officeView.status).toBe('titular_suspended_uncovered')
  })
})

describe('contract and shipment projection', () => {
  it('reads contract status, arrears and paid period from the export', () => {
    const contract = readContractStatus(frameAt(1), document())[0]!
    expect(contract.id).toBe(1)
    expect(contract.customerLabel).toBe('Guard depot')
    expect(contract.providerLabel).toBe('Supplier worksite')
    expect(contract.status).toBe('active')
    // `arrears` is a u64 period count in Rust, not a scaled quantity.
    expect(contract.arrearsPeriods).toBe(1)
    expect(contract.lastPaidPeriod).toBe(3)
    expect(contract.nextPeriod).toBe(4)
    expect(contract.wagePerPeriod).toEqual({ kind: 'known', scaled: 3_000 })
  })

  it('reads who fell short of the periods in arrears and the declared late terms', () => {
    const contract = (extra: Record<string, unknown>) => readContracts({ economy: { contracts: { '1': {
      id: 1, customer: 2, provider: 1, resource: 2, payment_resource: 3, quantity_per_period: 12_000,
      wage_per_period: 3_000, period_ticks: 5, last_paid_period: null, arrears: 3, next_period: 4,
      active: false, suspended: false, failed: true, failure_cause: 'x', ...extra } } } })[0]!
    const view = contract({
      shortfalls: [
        { periods: 2, side: 'provider', cause: 'shortage' },
        { periods: 1, side: 'both', cause: 'deferral' },
        { periods: 0, side: 'nobody', cause: 'shortage' },
      ],
      late: { due_after_ticks: 5, rate_ppm: 500_000, interest_period_ticks: 4, grace_ticks: 2, late_fee: 1_000, compound: true },
    })
    expect(view.shortfalls).toEqual([
      { periods: 2, side: 'provider', cause: 'shortage' },
      { periods: 1, side: 'both', cause: 'deferral' },
    ])
    expect(view.late).toEqual({ dueAfterTicks: 5, ratePpm: 500_000, interestPeriodTicks: 4, graceTicks: 2, lateFee: 1_000, compound: true })
    // Absent is "none on record", not an invented row.
    const bare = contract({})
    expect(bare.shortfalls).toEqual([])
    expect(bare.late).toBeNull()
  })

  it('shows a suspended contract as suspended and keeps the paid period', () => {
    const contract = readContractStatus(frameAt(3), document())[0]!
    expect(contract.status).toBe('suspended')
    expect(contract.lastPaidPeriod).toBe(4)
    expect(contract.arrearsPeriods).toBe(0)
  })

  it('does not fabricate a paid period when the export has none', () => {
    const contract = readContractStatus(frameAt(0), document())[0]!
    expect(contract.lastPaidPeriod).toBeNull()
  })

  it('reads shipment transit status from the actual shipment record', () => {
    const shipments = readShipments(frameAt(1), document())
    expect(shipments[0]!.status).toBe('in_transit')
    expect(shipments[0]!.fromLabel).toBe('Supplier worksite')
    expect(shipments[0]!.toLabel).toBe('Guard depot')
    expect(shipments[0]!.quantity).toEqual({ kind: 'known', scaled: 12_000 })
    expect(shipments[0]!.dispatchedAt).toBe(2)
    expect(shipments[0]!.arrivalAt).toBe(12)
    const delivered = readShipments(frameAt(3), document())
    expect(delivered[0]!.status).toBe('delivered')
  })

  it('reports an unrecognised shipment status as unknown, not delivered', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const world = frames[1]!.world as Record<string, unknown>
    const economy = world.economy as Record<string, unknown>
    const shipments = economy.shipments as Record<string, Record<string, unknown>>
    shipments['1']!.status = 'teleported'
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const shipment = readShipments(replay.document.frames[1]!, replay.document)[0]!
    expect(shipment.status).toBe('unknown')
    expect(shipment.rawStatus).toBe('teleported')
  })
})

describe('assessment projection', () => {
  it('uses the exported potential and binding bottleneck, not a computed guess', () => {
    const assessment = readAssessment(frameAt(2), document().labels)
    expect(assessment.potential).toEqual({ kind: 'known', value: 2 })
    expect(assessment.bottlenecks.map((entry) => entry.label)).toEqual([
      'Personnel',
      'Fuel (resource 2)',
    ])
    expect(assessment.bindingKnown).toBe(true)
  })

  it('describes unknown bottlenecks as unknown rather than dropping them', () => {
    expect(describeBottleneck({ capability: 'radio_license' }, document().labels).label).toBe(
      'Capability: radio_license',
    )
    expect(describeBottleneck('authority', document().labels).label).toBe('Authority')
    expect(describeBottleneck({ mystery: 1 }, document().labels).label).toBe(
      'Unrecognised bottleneck',
    )
  })
})

describe('evidence projection', () => {
  it('resolves the actual ledger rows named as new evidence', () => {
    const evidence = readEvidence(frameAt(1), document())
    expect(evidence.ledgerRows.map((row) => row.id)).toEqual([101])
    expect(evidence.ledgerRows[0]!.cause).toBe('contract_wage_payment')
    expect(evidence.ledgerRows[0]!.fromLabel).toBe('Supplier payroll')
    expect(evidence.ledgerRows[0]!.toLabel).toBe('Independent wallet')
    expect(evidence.ledgerRows[0]!.quantity).toEqual({ kind: 'known', scaled: 3_000 })
    expect(evidence.missingLedgerIds).toEqual([])
  })

  it('resolves each receipt through its own journal store', () => {
    const evidence = readEvidence(frameAt(0), document())
    const stores = evidence.receipts.map((receipt) => receipt.store)
    expect(stores).toEqual(['production', 'contract', 'operation'])
    expect(evidence.receipts.every((receipt) => receipt.found)).toBe(true)
    const contract = evidence.receipts.find((receipt) => receipt.store === 'contract')!
    expect(contract.id).toBe('contract-1')
    expect(contract.summary).toContain('contract')
  })

  it('marks a receipt id absent from its journal as missing, never as verified', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const evidence = frames[1]!.evidence as Record<string, unknown>
    evidence.receipts = [{ store: 'contract', id: 'contract-does-not-exist' }]
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const resolved = readEvidence(replay.document.frames[1]!, replay.document)
    expect(resolved.receipts[0]!.found).toBe(false)
    expect(resolved.receipts[0]!.summary).toBe('Not found in the exported contract journal')
  })

  it('reports a ledger id that is named but absent from the snapshot', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const evidence = frames[1]!.evidence as Record<string, unknown>
    evidence.ledger_ids = [101, 999]
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const resolved = readEvidence(replay.document.frames[1]!, replay.document)
    expect(resolved.ledgerRows.map((row) => row.id)).toEqual([101])
    expect(resolved.missingLedgerIds).toEqual([999])
  })

  it('only treats ids listed in the frame as new rows, never the whole ledger', () => {
    const evidence = readEvidence(frameAt(3), document())
    expect(evidence.ledgerRows.map((row) => row.id)).toEqual([103])
    expect(evidence.ledgerRows.length).toBe(1)
  })
})

describe('trends', () => {
  it('builds series from the real frames, one point per frame', () => {
    const replay = document()
    const trends = buildTrends(replay)
    expect(trends.depotFuel.points.map((point) => point.frameId)).toEqual([
      'frame-0000',
      'frame-0001',
      'frame-0002',
      'frame-0003',
    ])
    expect(trends.depotFuel.points.map((point) => point.value)).toEqual([2_000, 4_500, 4_500, 16_500])
    expect(trends.depotFuel.known).toBe(true)
  })

  it('keeps a gap as null instead of drawing a fake zero', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const world = frames[1]!.world as Record<string, unknown>
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    accounts['2']!.balances = {}
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const trends = buildTrends(replay.document)
    expect(trends.depotFuel.points[1]!.value).toBeNull()
    expect(trends.depotFuel.points[0]!.value).toBe(2_000)
  })

  it('accumulates actual wage ledger rows per frame', () => {
    const trends = buildTrends(document())
    expect(trends.wages.points.map((point) => point.value)).toEqual([0, 3_000, 6_000, 6_000])
    expect(trends.wages.known).toBe(true)
    expect(trends.wages.unit).toBe('Credits')
  })

  it('reports the whole series as unknown when no frame exposes the metric', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    for (const frame of frames) {
      const world = frame.world as Record<string, unknown>
      const economy = world.economy as Record<string, unknown>
      const accounts = economy.accounts as Record<string, Record<string, unknown>>
      accounts['5']!.balances = {}
    }
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const trends = buildTrends(replay.document)
    expect(trends.independentCredits.known).toBe(false)
    expect(trends.independentCredits.points.every((point) => point.value === null)).toBe(true)
  })
})

describe('overview projection', () => {
  it('reports the four required metrics with export-derived values', () => {
    const overview = readOverview(document(), frameAt(3))
    expect(overview.depotFuel.available).toEqual({ kind: 'known', scaled: 16_500 })
    expect(overview.patrolPotential).toEqual({ kind: 'known', value: 4 })
    expect(overview.patrolBottlenecks).toEqual([])
    expect(overview.independentCredits).toEqual({ kind: 'known', scaled: 6_500 })
    expect(overview.legalStates.map((entry) => entry.personId)).toContain(20)
  })

  it('shows custody without claiming guilt in the overview', () => {
    const overview = readOverview(document(), frameAt(2))
    const director = overview.legalStates.find((entry) => entry.personId === 20)!
    expect(director.legalStatus).toBe('detained')
    expect(director.guilt).toBe('not_established')
  })

  it('keeps counts unknown when the snapshot is unreadable', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    frames[2]!.world = null
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const overview = readOverview(replay.document, replay.document.frames[2]!)
    expect(overview.peopleCount.kind).toBe('unknown')
    expect(overview.accountCount.kind).toBe('unknown')
    expect(overview.depotFuel.available.kind).toBe('unknown')
  })

  it('notes when the export has no independent wallet at all', () => {
    const raw = clone(createFixture()) as Record<string, unknown>
    const frames = raw.frames as Array<Record<string, unknown>>
    const world = frames[0]!.world as Record<string, unknown>
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, unknown>
    delete accounts['5']
    const replay = parseReplayDocument(raw)
    expect(replay.ok).toBe(true)
    if (!replay.ok) return
    const overview = readOverview(replay.document, replay.document.frames[0]!)
    expect(overview.independentCredits.kind).toBe('unknown')
    expect(overview.notes.join(' ')).toMatch(/independent/i)
  })
})
