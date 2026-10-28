import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import { formatScaledValue } from './quantity'
import type { ReplayLabels } from './replay'
import {
  SCHEDULED_WORK_RULES,
  readBlockedReasons,
  readScheduledWork,
  readScheduledWorkEvents,
  resolveCausalParent,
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

/**
 * `maintenanceFixture.json` is real runtime output from the 12-tick
 * fuel-shortage laboratory: `{tick, world, events}`. It contains
 * `maintenance_completed` ×2, `maintenance_blocked` ×1 with a typed
 * `insufficient_stock` reason, production events caused by maintenance, and
 * host `command_applied` resupplies. It is read, never edited.
 */
function loadMaintenanceFixture(): ScheduledWorkFixture {
  const path = new URL('./maintenanceFixture.json', import.meta.url)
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
  it('declares the rule ids it owns', () => {
    expect(SCHEDULED_WORK_RULES).toEqual([
      'world.production.v1',
      'world.contracts.v1',
      'world.justice.v1',
    ])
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

describe('maintenance events (fuel-shortage laboratory fixture)', () => {
  function maintenanceEvents(): readonly ScheduledWorkEventView[] {
    const fixture = loadMaintenanceFixture()
    return readScheduledWork(fixture.world, NO_LABELS, fixture.events).events
  }

  it('names maintenance_completed and maintenance_blocked instead of the generic fallback', () => {
    const events = maintenanceEvents()
    expect(events.map((event) => event.id)).toEqual(
      expect.arrayContaining([30, 73, 116]),
    )

    const completed = eventById(events, 30)
    expect(completed.kind).toBe('maintenance_completed')
    expect(completed.knownKind).toBe(true)
    expect(completed.scheduleId).toBe('overhaul')
    expect(completed.covers).toEqual(['generator'])
    expect(completed.accountId).toBe(1)
    expect(completed.resourceId).toBe(4)
    expect(completed.quantity).toEqual({ kind: 'known', scaled: 2_000 })
    expect(completed.resultOutcome).toBe('completed')
    expect(completed.blocked).toEqual([])

    const blocked = eventById(events, 73)
    expect(blocked.kind).toBe('maintenance_blocked')
    expect(blocked.knownKind).toBe(true)
    expect(blocked.resultOutcome).toBe('blocked')
  })

  it('keeps the typed insufficient_stock reason verbatim with scaled needed/available', () => {
    const blocked = eventById(maintenanceEvents(), 73)
    expect(blocked.blocked).toHaveLength(1)
    const reason = blocked.blocked[0]!
    expect(reason.tag).toBe('insufficient_stock')
    expect(reason.state).toBe('insufficient_stock')
    expect(reason.label).toBe('insufficient_stock')
    expect(reason.resourceId).toBe(4)
    expect(reason.quantities).toEqual([
      { field: 'needed', value: { kind: 'known', scaled: 2_000 } },
      { field: 'available', value: { kind: 'known', scaled: 1_000 } },
    ])
    // Formatted through the canonical scaled formatter: no float arithmetic.
    expect(formatScaledValue(reason.quantities[0]!.value, 1_000)).toBe('2.000')
    expect(formatScaledValue(reason.quantities[1]!.value, 1_000)).toBe('1.000')
  })

  it('keeps the maintenance denial on production distinct from the typed maintenance reason', () => {
    const events = maintenanceEvents()
    const production = eventById(events, 74)
    expect(production.kind).toBe('production_blocked')
    expect(production.blocked.map((reason) => reason.label)).toEqual(['maintenance: denied'])
    expect(production.blocked[0]!.tag).toBe('maintenance')
    expect(production.blocked[0]!.state).toBe('denied')
  })

  it('links a blocked production event to the maintenance event that denied it', () => {
    const fixture = loadMaintenanceFixture()
    const production = readScheduledWorkEvents(fixture.events).find((event) => event.id === 74)!
    expect(production.causedBy).toContain(73)

    const parent = resolveCausalParent(fixture.events, 73)
    expect(parent.status).toBe('scheduled')
    if (parent.status !== 'scheduled') return
    expect(parent.event.kind).toBe('maintenance_blocked')
    expect(parent.event.scheduleId).toBe('overhaul')
  })

  it('reports an absent maintenance quantity as unknown, never as zero', () => {
    const fixture = loadMaintenanceFixture()
    const events = JSON.parse(JSON.stringify(fixture.events)) as Array<Record<string, unknown>>
    const maintenance = events.find((event) => event.id === 30)!
    const inputs = maintenance.inputs as Record<string, unknown>
    delete inputs.quantity

    const completed = readScheduledWorkEvents(events).find((event) => event.id === 30)!
    expect(completed.quantity).toEqual({ kind: 'unknown' })
    expect(completed.blocked).toEqual([])
  })
})

describe('contract receipt sequences', () => {
  it('reads receipt_sequence from inputs.result for contract receipts', () => {
    const events = readScheduledWork(
      loadFixture().world,
      NO_LABELS,
      loadFixture().events,
    ).events

    expect(eventById(events, 5).receiptSequence).toBe(3)
    expect(eventById(events, 16).receiptSequence).toBe(5)
    // Production receipts keep the field at the top level of `inputs`.
    expect(eventById(events, 4).receiptSequence).toBe(3)
    // The raw JSON stays available for inspection.
    expect(eventById(events, 5).raw).toMatchObject({
      inputs: { result: { receipt_sequence: 3 } },
    })
  })
})

describe('causal parent resolution', () => {
  it('resolves a real command_applied parent outside the scheduled-work list', () => {
    const fixture = loadMaintenanceFixture()
    const event = readScheduledWorkEvents(fixture.events).find((entry) => entry.id === 63)!
    expect(event.causedBy).toEqual([30, 62])

    const parent = resolveCausalParent(fixture.events, 62)
    expect(parent.status).toBe('external')
    if (parent.status !== 'external') return
    expect(parent.event.id).toBe(62)
    expect(parent.event.rawKind).toBe('command_applied')
    expect(parent.event.ruleId).toBe('runtime.command.apply.v1')
    expect(parent.event.knownKind).toBe(false)
    // The resupply is the causal parent; the scheduled production event is not
    // filtered away just because its parent is not listed.
    expect(event.id).toBe(63)
  })

  it('marks a parent that is not in the supplied events as missing', () => {
    const fixture = loadMaintenanceFixture()
    expect(resolveCausalParent(fixture.events, 999_999)).toEqual({ status: 'missing' })
  })
})

describe('justice events (projection unit test, minimal event literal)', () => {
  /**
   * There is no justice runtime fixture yet, so this is deliberately a minimal
   * wire-shaped literal, not recorded output. It exercises the generic
   * `justice_<kind>_applied` / `justice_<kind>_rejected` projection only.
   */
  const justiceEvents = [
    {
      id: 200,
      kind: 'justice_record_finding_applied',
      rule_id: 'world.justice.v1',
      tick: 6,
      message: 'Scheduled justice record_finding case-1',
      actor: null,
      inputs: {
        schedule_id: 'case-1',
        input_id: 'justice:record_finding:case-1:6',
        due: 6,
        result: true,
      },
      reason_code: 'applied',
      caused_by: [],
      effects: [],
    },
    {
      id: 201,
      kind: 'justice_execute_order_rejected',
      rule_id: 'world.justice.v1',
      tick: 7,
      message: 'Scheduled justice execute_order order-1',
      actor: null,
      inputs: {
        schedule_id: 'order-1',
        input_id: 'justice:execute_order:order-1:7',
        due: 7,
        result: { error: 'DomainRejected(NotAuthorized)' },
      },
      reason_code: 'domain_rejected',
      caused_by: [200],
      effects: [],
    },
  ]

  it('projects justice_<kind>_applied and justice_<kind>_rejected as known kinds', () => {
    const events = readScheduledWorkEvents(justiceEvents)
    expect(events.map((event) => event.rawKind)).toEqual([
      'justice_record_finding_applied',
      'justice_execute_order_rejected',
    ])
    expect(events.every((event) => event.knownKind)).toBe(true)
    expect(events.every((event) => event.ruleId === 'world.justice.v1')).toBe(true)
  })

  it('keeps kind, schedule_id, input_id, due and the result or error legible', () => {
    const events = readScheduledWorkEvents(justiceEvents)
    const applied = eventById(events, 200)
    expect(applied.justiceKind).toBe('record_finding')
    expect(applied.justiceOutcome).toBe('applied')
    expect(applied.scheduleId).toBe('case-1')
    expect(applied.inputId).toBe('justice:record_finding:case-1:6')
    expect(applied.due).toBe(6)
    expect(applied.rawResult).toBe(true)
    expect(applied.resultError).toBeNull()

    const rejected = eventById(events, 201)
    expect(rejected.justiceKind).toBe('execute_order')
    expect(rejected.justiceOutcome).toBe('rejected')
    expect(rejected.scheduleId).toBe('order-1')
    expect(rejected.inputId).toBe('justice:execute_order:order-1:7')
    expect(rejected.due).toBe(7)
    expect(rejected.resultError).toBe('DomainRejected(NotAuthorized)')
    expect(rejected.causedBy).toEqual([200])
  })
})
