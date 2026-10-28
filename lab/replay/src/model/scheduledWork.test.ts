import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import { formatScaledValue } from './quantity'
import type { ReplayLabels } from './replay'
import {
  SCHEDULED_WORK_RULES,
  readBlockedReasons,
  readScheduledWork,
  readScheduledWorkEvents,
  type ScheduledWorkEventView,
} from './projections'

/**
 * `scheduledWorkFixture.json` is real runtime output: `{tick, world, events}` at
 * tick 4 of a 3-person laboratory. It is read, never edited: these tests assert
 * the projection against the wire shapes the runtime actually wrote.
 */
interface ScheduledWorkFixture {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function loadFixture(): ScheduledWorkFixture {
  const path = new URL('./scheduledWorkFixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as ScheduledWorkFixture
}

function fixtureWorld(): Record<string, unknown> {
  return JSON.parse(JSON.stringify(loadFixture().world)) as Record<string, unknown>
}

const NO_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

function eventById(events: readonly ScheduledWorkEventView[], id: number): ScheduledWorkEventView {
  const found = events.find((event) => event.id === id)
  if (!found) throw new Error(`event ${id} was not projected`)
  return found
}

describe('production receipts projection', () => {
  it('projects sequence, tick, input id, recipe and outcome for every receipt', () => {
    const view = readScheduledWork(loadFixture().world, NO_LABELS)
    expect(view.receipts.map((receipt) => receipt.sequence)).toEqual([1, 2, 3, 4, 5])

    const scheduled = view.receipts[1]!
    expect(scheduled.tick).toBe(1)
    expect(scheduled.inputId).toBe('schedule:kitchen:1')
    expect(scheduled.command).toBe('produce')
    expect(scheduled.recipeId).toBe(1)
    expect(scheduled.recipeLabel).toBe('Recipe 1')
    expect(scheduled.outputResourceId).toBe(2)
    expect(scheduled.outcome).toBe('completed')
    expect(scheduled.rawOutcome).toBe('completed')
    expect(scheduled.blocked).toEqual([])
  })

  it('classifies registered, completed and blocked outcomes without inventing one', () => {
    const view = readScheduledWork(loadFixture().world, NO_LABELS)
    expect(view.receipts.map((receipt) => receipt.outcome)).toEqual([
      'registered',
      'completed',
      'blocked',
      'completed',
      'blocked',
    ])
    expect(view.receipts[0]!.rawOutcome).toBe('registered')
  })

  it('keeps each blocked bottleneck verbatim as a typed reason', () => {
    const blocked = readScheduledWork(loadFixture().world, NO_LABELS).receipts[2]!.blocked
    expect(blocked).toHaveLength(1)
    expect(blocked[0]!.tag).toBe('maintenance')
    expect(blocked[0]!.state).toBe('unknown')
    expect(blocked[0]!.label).toBe('maintenance: unknown')
    expect(blocked[0]!.raw).toEqual({ maintenance: 'unknown' })
  })

  it('never collapses unknown, unsupported, temporarily_unavailable and denied into one reason', () => {
    const world = fixtureWorld()
    const journal = world.production_journal as Record<string, unknown>
    const receipts = journal.receipts as Array<Record<string, unknown>>
    receipts[2]!.outcome = {
      blocked: [
        { maintenance: 'unknown' },
        { access: 'unsupported' },
        { labor: 'temporarily_unavailable' },
        { access: 'denied' },
      ],
    }

    const blocked = readScheduledWork(world, NO_LABELS).receipts[2]!.blocked
    expect(blocked.map((reason) => reason.state)).toEqual([
      'unknown',
      'unsupported',
      'temporarily_unavailable',
      'denied',
    ])
    expect(blocked.map((reason) => reason.label)).toEqual([
      'maintenance: unknown',
      'access: unsupported',
      'labor: temporarily_unavailable',
      'access: denied',
    ])
    // Four distinct typed reasons, not one normalised "blocked" verdict.
    expect(new Set(blocked.map((reason) => `${reason.tag}:${reason.state}`)).size).toBe(4)
  })

  it('reports an unrecognised outcome as unknown instead of a domain decision', () => {
    const world = fixtureWorld()
    const journal = world.production_journal as Record<string, unknown>
    const receipts = journal.receipts as Array<Record<string, unknown>>
    receipts[1]!.outcome = 'rejected'

    const receipt = readScheduledWork(world, NO_LABELS).receipts[1]!
    expect(receipt.outcome).toBe('unknown')
    expect(receipt.rawOutcome).toBe('rejected')
    expect(receipt.blocked).toEqual([])
  })

  it('reads recipe input quantities as scaled values, never floats', () => {
    const receipt = readScheduledWork(loadFixture().world, NO_LABELS).receipts[1]!
    expect(receipt.inputs).toEqual([
      { resourceId: 1, quantity: { kind: 'known', scaled: 500 } },
    ])

    const world = fixtureWorld()
    const journal = world.production_journal as Record<string, unknown>
    const receipts = journal.receipts as Array<Record<string, unknown>>
    const snapshot = receipts[1]!.recipe_snapshot as Record<string, unknown>
    snapshot.inputs = [[1, 1.5]]
    const tampered = readScheduledWork(world, NO_LABELS).receipts[1]!
    expect(tampered.inputs[0]!.quantity).toEqual({ kind: 'invalid' })
  })

  it('keeps a missing production journal unknown rather than empty-success', () => {
    const world = fixtureWorld()
    delete world.production_journal
    const view = readScheduledWork(world, NO_LABELS)
    expect(view.receipts).toEqual([])
    expect(view.notes.join(' ')).toMatch(/production journal/i)
  })
})

describe('contract lifecycle projection', () => {
  it('extends the contract view with failure cause, arrears and period terms', () => {
    const contracts = readScheduledWork(loadFixture().world, NO_LABELS).contracts
    expect(contracts.map((contract) => contract.id)).toEqual([1, 2])

    const failed = contracts[1]!
    expect(failed.status).toBe('failed')
    expect(failed.failureCause).toBe('next_period_unfunded')
    expect(failed.lastPaidPeriod).toBe(1)
    expect(failed.nextPeriod).toBe(2)
    // A recorded u64 period count of zero is a known zero, not unknown.
    expect(failed.arrearsPeriods).toBe(0)
    expect(failed.quantityPerPeriod).toEqual({ kind: 'known', scaled: 1_000 })
    expect(failed.wagePerPeriod).toEqual({ kind: 'known', scaled: 6_000 })
    expect(failed.periodTicks).toBe(2)
    expect(failed.active).toBe(false)
    expect(failed.suspended).toBe(false)

    const active = contracts[0]!
    expect(active.status).toBe('active')
    expect(active.failureCause).toBeNull()
    expect(active.lastPaidPeriod).toBe(2)
    expect(active.nextPeriod).toBe(3)
  })

  it('formats per-period quantities through the existing scaled formatter', () => {
    const contracts = readScheduledWork(loadFixture().world, NO_LABELS).contracts
    expect(formatScaledValue(contracts[1]!.wagePerPeriod, 1_000)).toBe('6.000')
    expect(formatScaledValue(contracts[1]!.quantityPerPeriod, 1_000)).toBe('1.000')
  })

  it('reads a cancelled contract as cancelled, not as a payment failure', () => {
    const world = fixtureWorld()
    const economy = world.economy as Record<string, unknown>
    const contracts = economy.contracts as Record<string, Record<string, unknown>>
    contracts['1']!.active = false
    contracts['1']!.cancelled = true

    const contract = readScheduledWork(world, NO_LABELS).contracts[0]!
    expect(contract.status).toBe('cancelled')
    expect(contract.failureCause).toBeNull()
  })

  it('reads a suspended contract as suspended', () => {
    const world = fixtureWorld()
    const economy = world.economy as Record<string, unknown>
    const contracts = economy.contracts as Record<string, Record<string, unknown>>
    contracts['1']!.suspended = true

    const contract = readScheduledWork(world, NO_LABELS).contracts[0]!
    expect(contract.status).toBe('suspended')
    expect(contract.suspended).toBe(true)
  })

  it('does not fabricate a failure cause or arrears count', () => {
    const world = fixtureWorld()
    const economy = world.economy as Record<string, unknown>
    const contracts = economy.contracts as Record<string, Record<string, unknown>>
    contracts['2']!.failure_cause = null
    delete contracts['2']!.arrears

    const contract = readScheduledWork(world, NO_LABELS).contracts[1]!
    expect(contract.failureCause).toBeNull()
    expect(contract.arrearsPeriods).toBeNull()
    expect(contract.status).toBe('failed')
  })
})

describe('scheduled-work event projection', () => {
  it('declares the two rule ids it owns', () => {
    expect(SCHEDULED_WORK_RULES).toEqual(['world.production.v1', 'world.contracts.v1'])
  })

  it('selects only production and contract rule events, in recorded order', () => {
    const events = readScheduledWork(loadFixture().world, NO_LABELS, loadFixture().events).events
    expect(events.map((event) => event.id)).toEqual([0, 4, 5, 6, 7, 11, 15, 16])
    for (const event of events) {
      expect(SCHEDULED_WORK_RULES as readonly string[]).toContain(event.ruleId)
    }
  })

  it('projects the known scheduled-work kinds as known', () => {
    const events = readScheduledWork(loadFixture().world, NO_LABELS, loadFixture().events).events
    expect(events.map((event) => event.kind)).toEqual([
      'production_completed',
      'production_blocked',
      'contract_period_settled',
      'contract_period_settled',
      'contract_failed',
      'production_completed',
      'production_blocked',
      'contract_period_settled',
    ])
    expect(events.every((event) => event.knownKind)).toBe(true)
  })

  it('keeps recorded cause, reason code and causal links for a failed contract period', () => {
    const failed = eventById(readScheduledWork(loadFixture().world, NO_LABELS, loadFixture().events).events, 7)
    expect(failed.kind).toBe('contract_failed')
    expect(failed.knownKind).toBe(true)
    expect(failed.contractId).toBe(2)
    expect(failed.cause).toBe('next_period_unfunded')
    expect(failed.reasonCode).toBe('insufficient_resources')
    expect(failed.causedBy).toEqual([6])
    expect(failed.message).toBe('Local contract 2 failed: next_period_unfunded')
  })

  it('keeps the blocked reasons recorded on a production_blocked event', () => {
    const blocked = eventById(
      readScheduledWork(loadFixture().world, NO_LABELS, loadFixture().events).events,
      4,
    )
    expect(blocked.kind).toBe('production_blocked')
    expect(blocked.scheduleId).toBe('kitchen-unmaintained')
    expect(blocked.inputId).toBe('schedule:kitchen-unmaintained:2')
    expect(blocked.receiptSequence).toBe(3)
    expect(blocked.blocked.map((reason) => reason.label)).toEqual(['maintenance: unknown'])
  })

  it('renders unknown future kinds generically without dropping them', () => {
    const futureEvents = [
      {
        id: 99,
        kind: 'contract_shipment_arrived',
        rule_id: 'world.contracts.v1',
        tick: 5,
        message: 'Contract shipment arrived',
        inputs: { contract: 1, shipment: 7 },
        reason_code: 'applied',
        actor: null,
        caused_by: [16],
        effects: [],
      },
      {
        id: 100,
        kind: 'contract_arrival_rejected',
        rule_id: 'world.contracts.v1',
        tick: 5,
        message: 'Contract arrival rejected',
        inputs: { contract: 1, shipment: 7, cause: 'route_blocked' },
        caused_by: [99],
        effects: [],
      },
    ]

    const events = readScheduledWork(loadFixture().world, NO_LABELS, [
      ...loadFixture().events,
      ...futureEvents,
    ]).events
    expect(events.map((event) => event.id)).toContain(99)
    expect(events.map((event) => event.id)).toContain(100)

    const arrived = eventById(events, 99)
    expect(arrived.kind).toBe('unknown')
    expect(arrived.knownKind).toBe(false)
    expect(arrived.rawKind).toBe('contract_shipment_arrived')
    expect(arrived.contractId).toBe(1)
    expect(arrived.shipmentId).toBe(7)
    expect(arrived.causedBy).toEqual([16])

    const rejected = eventById(events, 100)
    expect(rejected.rawKind).toBe('contract_arrival_rejected')
    expect(rejected.cause).toBe('route_blocked')
    expect(rejected.causedBy).toEqual([99])
  })

  it('ignores malformed events instead of throwing', () => {
    const messy: readonly unknown[] = [
      null,
      7,
      'not an event',
      {},
      { id: 'a', rule_id: 'world.contracts.v1' },
      {
        id: 50,
        kind: 'contract_period_arrears',
        rule_id: 'world.contracts.v1',
        tick: 5,
        inputs: 'not an object',
        caused_by: 'not an array',
      },
    ]
    const events = readScheduledWorkEvents(messy)
    expect(events.map((event) => event.id)).toEqual([null, 50])
    expect(events[1]!.causedBy).toEqual([])
    expect(events[1]!.contractId).toBeNull()
    expect(events[1]!.kind).toBe('contract_period_arrears')
  })

  it('exposes no events for a snapshot without recorded events', () => {
   expect(readScheduledWorkEvents([])).toEqual([])
  })
})

describe('scheduled work view', () => {
  it('composes receipts, contracts and events from one snapshot', () => {
    const fixture = loadFixture()
    const view = readScheduledWork(fixture.world, NO_LABELS, fixture.events)
    expect(view.receipts).toHaveLength(5)
    expect(view.contracts).toHaveLength(2)
    expect(view.events).toHaveLength(8)
    expect(view.notes).toEqual([])
  })

  it('degrades to empty world views with a note when the world is unreadable', () => {
    const view = readScheduledWork(null, NO_LABELS, loadFixture().events)
    expect(view.receipts).toEqual([])
    expect(view.contracts).toEqual([])
    // Events come from the snapshot, not from the World; they still project.
    expect(view.events).toHaveLength(8)
    expect(view.notes.join(' ')).toMatch(/world snapshot/i)
  })

  it('projects the snapshot without mutating it or inferring stocks', () => {
    const fixture = loadFixture()
    const before = JSON.stringify(fixture.world)
    readScheduledWork(fixture.world, NO_LABELS, fixture.events)
    expect(JSON.stringify(fixture.world)).toBe(before)
  })
})

describe('quantity-bearing blocked reasons', () => {
  it('exposes shortage and exhaustion quantities as scaled values, never raw integers', () => {
    const reasons = readBlockedReasons([
      { input_shortage: { resource: 1, needed: 1_500_000, available: 200_000 } },
      { output_exhausted: { remaining: 0 } },
      { labor_exhausted: { remaining: 2_500 } },
    ])
    expect(reasons.map((reason) => reason.tag)).toEqual([
      'input_shortage',
      'output_exhausted',
      'labor_exhausted',
    ])
    expect(reasons[0]!.resourceId).toBe(1)
    expect(reasons[0]!.quantities).toEqual([
      { field: 'needed', value: { kind: 'known', scaled: 1_500_000 } },
      { field: 'available', value: { kind: 'known', scaled: 200_000 } },
    ])
    // A recorded zero remaining is a known zero, not unknown.
    expect(reasons[1]!.quantities).toEqual([
      { field: 'remaining', value: { kind: 'known', scaled: 0 } },
    ])
    expect(formatScaledValue(reasons[2]!.quantities[0]!.value, 1_000)).toBe(
      formatScaledValue({ kind: 'known', scaled: 2_500 }, 1_000),
    )
    for (const reason of reasons) {
      expect(reason.label).not.toMatch(/\d{4,}/)
    }
  })

  it('keeps availability reasons free of invented quantities', () => {
    const [reason] = readBlockedReasons([{ maintenance: 'unknown' }])
    expect(reason!.quantities).toEqual([])
    expect(reason!.resourceId).toBeNull()
    expect(reason!.label).toBe('maintenance: unknown')
  })
})
