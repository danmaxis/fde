import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import {
  pageActivityPeople,
  readActivity,
  type ActivityView,
  type PersonActivityView,
} from './activity'
import type { ReplayLabels } from './replay'

/**
 * `fde15Fixture.json` and `maintenanceFixture.json` are real runtime output:
 * `{tick, world, events}`. They are read, never edited. These tests assert the
 * daily-life projection against the wire shapes the runtime actually wrote and
 * patch only a handful of fields when a state (suspension, transit, remote
 * dispatch) is not present in the recorded scenario.
 */
interface Snapshot {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function load(name: string): Snapshot {
  const path = new URL(`./${name}`, import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as Snapshot
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function worldOf(fixture: Snapshot): Record<string, unknown> {
  return clone(fixture.world)
}

function people(world: Record<string, unknown>): Record<string, Record<string, unknown>> {
  const value = world.people
  if (typeof value !== 'object' || value === null || Array.isArray(value)) throw new Error('people missing')
  return value as Record<string, Record<string, unknown>>
}

function person(world: Record<string, unknown>, id: number): Record<string, unknown> {
  const value = people(world)[String(id)]
  if (!value) throw new Error(`person ${id} missing from the fixture`)
  return value
}

function byId(view: ActivityView, id: number): PersonActivityView {
  const found = view.people.find((entry) => entry.id === id)
  if (!found) throw new Error(`person ${id} was not projected`)
  return found
}

function kindCounts(entries: readonly { readonly kind: string; readonly count: number }[]) {
  return Object.fromEntries(entries.map((entry) => [entry.kind, entry.count]))
}

const NO_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

describe('current activity from recorded facts', () => {
  it('reads pending, completed and idle without inventing work or walking', () => {
    const fixture = load('fde15Fixture.json')
    const view = readActivity(fixture.world, fixture.events)

    const pending = byId(view, 1)
    expect(pending.status).toBe('pending')
    expect(pending.busy).toBe(true)
    expect(pending.available).toBe(true)
    expect(pending.activityKind).toBe('work')
    expect(pending.actionId).toBe(3)
    expect(pending.remaining).toBe(1)
    expect(pending.startedTick).toBe(15)
    expect(pending.journey).toBeNull()

    // The fixture records work completed exactly at the current tick.
    const completed = byId(view, 4)
    expect(completed.status).toBe('completed')
    expect(completed.busy).toBe(false)
    expect(completed.activityKind).toBe('work')
    expect(completed.lastCompleted).toEqual({ actionId: null, kind: 'work', tick: 15 })

    // Removing the completion record leaves no current action: idle, not work.
    const idleWorld = worldOf(fixture)
    person(idleWorld, 4).activity_history = []
    person(idleWorld, 4).last_event_tick = null
    const idle = byId(readActivity(idleWorld, []), 4)
    expect(idle.status).toBe('idle')
    expect(idle.activityKind).toBeNull()
    expect(idle.lastCompleted).toBeNull()

    // Activity is never turned into movement.
    expect(JSON.stringify(view)).not.toMatch(/walking/i)
  })

  it('separates busy and unavailable from failure', () => {
    const fixture = load('fde15Fixture.json')
    const view = readActivity(fixture.world, fixture.events)

    // Person 4 was skipped as busy at the current tick: not a failure.
    const busy = byId(view, 4)
    expect(busy.latestDecision?.outcome).toBe('busy')
    expect(busy.latestDecision?.outcomeLabel).toContain('Busy')
    expect(busy.latestDecision?.outcomeLabel).toContain('not a failure')
    expect(busy.latestDecision?.tick).toBe(15)
    expect(busy.latestDecision?.ageTicks).toBe(0)
    expect(busy.latestDecision?.stale).toBe(false)

    const custodyWorld = worldOf(fixture)
    person(custodyWorld, 2).legal_status = { detained: { since: 7 } }
    const custodyEvents = fixture.events
      .filter((entry) => {
        const event = entry as Record<string, unknown>
        return !(event.actor === 2 && (event.kind === 'decision' || event.kind === 'decision_skipped'))
      })
      .concat([{
        id: 99_001, tick: 15, actor: 2, kind: 'decision_skipped', rule_id: 'runtime.eligibility.v1',
        reason_code: 'ineligible', inputs: null, effects: [], caused_by: [], message: 'Actor unavailable',
      }])
    const custody = byId(readActivity(custodyWorld, custodyEvents), 2)
    expect(custody.available).toBe(false)
    expect(custody.availabilityLabel).toContain('in custody since tick 7')
    expect(custody.latestDecision?.outcome).toBe('unavailable')
    expect(custody.latestDecision?.outcomeLabel).toContain('not a failure')

    // Neither a busy skip nor an unavailable skip is rendered as a failed action.
    expect(JSON.stringify(view)).not.toMatch(/"failed"/)
    expect(JSON.stringify(readActivity(custodyWorld, custodyEvents))).not.toMatch(/"failed"/)
  })

  it('shows a recorded suspension and an in-transit journey as distinct states', () => {
    const fixture = load('fde15Fixture.json')
    const world = worldOf(fixture)
    person(world, 2).suspended_activity = {
      activity: { kind: 'rest', physical: true, remaining: 2, reservation: null, started: 8 },
      interrupted_at: 10,
      reason: 'custody',
      renewed_reservation: null,
    }
    const movement = world.movement as Record<string, unknown>
    movement.active_journeys = { '3': 1 }
    movement.journeys = {
      '1': {
        id: 1, actor: 3, route_id: 'R1', route_input_id: 'route-observed', path: [1, 2],
        from: 1, to: 2, started_at: 15, eta: 18, duration: 5, remaining: 3,
        last_progress_at: 15, receipt_transaction_id: 9, status: 'in_transit',
        interruption_input: null,
      },
    }

    const view = readActivity(world, fixture.events)
    const suspended = byId(view, 2)
    expect(suspended.status).toBe('suspended')
    expect(suspended.busy).toBe(true)
    expect(suspended.suspended?.reason).toBe('custody')
    expect(suspended.suspended?.interruptedAt).toBe(10)
    expect(suspended.activityKind).toBe('rest')

    const journey = byId(view, 3)
    expect(journey.status).toBe('journey')
    expect(journey.busy).toBe(true)
    expect(journey.journey?.routeId).toBe('R1')
    expect(journey.journey?.from).toBe(1)
    expect(journey.journey?.to).toBe(2)
    expect(journey.journey?.status).toBe('in_transit')
    expect(journey.journey?.remaining).toBe(3)
    expect(journey.journey?.eta).toBe(18)

    // A work activity never fabricates a walk; only the recorded journey has a route.
    expect(suspended.journey).toBeNull()
    expect(JSON.stringify(view)).not.toMatch(/walking/i)
  })
})

describe('cumulative completion and decisions', () => {
  it('counts completed actions from world.receipts, not from the event window', () => {
    const fixture = load('fde15Fixture.json')
    const noEvents = readActivity(fixture.world, [])
    const person1 = byId(noEvents, 1)

    // fde15 records 10 settled actions for person 1 and 91 overall.
    expect(person1.completed.total).toBe(10)
    expect(kindCounts(person1.completed.byKind)).toEqual({ rest: 4, work: 2, eat: 2, socialize: 2 })
    expect(noEvents.completedTotal).toBe(91)
    expect(kindCounts(noEvents.actionKinds)).toEqual({ rest: 24, work: 24, socialize: 23, eat: 16, purchase_food: 4 })

    // The same totals survive a window that contains nothing at all.
    const fullWindow = readActivity(fixture.world, fixture.events)
    expect(byId(fullWindow, 1).completed.total).toBe(person1.completed.total)
    expect(fullWindow.completedTotal).toBe(noEvents.completedTotal)
  })

  it('reports the latest decision tick, staleness and blocking reasons, unknown outside the window', () => {
    const fixture = load('fde15Fixture.json')
    const current = readActivity(fixture.world, fixture.events)
    const latest = byId(current, 1).latestDecision
    expect(latest?.tick).toBe(15)
    expect(latest?.ageTicks).toBe(0)
    expect(latest?.stale).toBe(false)
    expect(latest?.outcome).toBe('selected')
    expect(latest?.selectedActionId).toBe(3)
    expect(latest?.blockers).toEqual([{ actionId: 1, reason: 'over_budget', label: 'Over budget' }])

    const oldWindow = fixture.events.filter((entry) => (entry as Record<string, unknown>).tick === 5)
    const old = byId(readActivity(fixture.world, oldWindow), 1).latestDecision
    expect(old?.tick).toBe(5)
    expect(old?.ageTicks).toBe(10)
    expect(old?.stale).toBe(true)

    const absent = byId(readActivity(fixture.world, []), 1)
    expect(absent.latestDecision).toBeNull()
  })

  it('labels site 1/2/4 unavailable food and real supplier deficits without calling them failures', () => {
    const fixture = load('fde15Fixture.json')
    const world = worldOf(fixture)
    const actors = world.actors as Record<string, Record<string, unknown>>
    for (const [id, site] of [[1, 1], [2, 2], [4, 4]] as const) {
      actors[String(id)] = { ...(actors[String(id)] ?? { person: id, account: id }), location: site }
    }
    const unavailable = [1, 2, 4].map((id) => ({
      id: 90_000 + id, tick: 15, actor: id, kind: 'decision', rule_id: 'people.bound_decision.v1',
      reason_code: 'no_candidate', effects: [], caused_by: [],
      inputs: {
        selected: null,
        scores: [],
        rejected: [{ action_id: 2, reason: 'known_unavailable' }],
        weights: { affinity: 1, commitment: 1, cost: 1, economic: 1, need: 10, principles: 1, risk: 1, resource_cost: {} },
      },
    }))
    const deficit = {
      id: 91_001, tick: 15, actor: null, kind: 'production_blocked', rule_id: 'world.production.v1',
      reason_code: 'insufficient_resources', effects: [], caused_by: [],
      inputs: {
        schedule_id: 'supplier', input_id: 'schedule:supplier:15', receipt_sequence: 15,
        outcome: { blocked: [{ input_shortage: { resource: 3, needed: 5_000, available: 0 } }] },
      },
    }
    const view = readActivity(world, [...fixture.events, ...unavailable, deficit])

    for (const [id, site] of [[1, 1], [2, 2], [4, 4]] as const) {
      const person = byId(view, id)
      expect(person.locationId).toBe(site)
      expect(person.latestDecision?.outcome).toBe('no_candidate')
      expect(person.latestDecision?.blockers[0]).toEqual({
        actionId: 2, reason: 'known_unavailable', label: 'Known unavailable',
      })
      expect(person.latestDecision?.outcomeLabel).toContain('not a failure')
    }

    const shortage = view.latestProductionShortage
    expect(shortage?.tick).toBe(15)
    expect(shortage?.scheduleId).toBe('supplier')
    expect(shortage?.reasons[0]?.resourceId).toBe(3)
    expect(shortage?.reasons[0]?.quantities).toEqual([
      { field: 'needed', value: { kind: 'known', scaled: 5_000 } },
      { field: 'available', value: { kind: 'known', scaled: 0 } },
    ])
  })
})

describe('needs, shortages, remote contracts and presentation', () => {
  it('shows all six needs with recorded values and never turns missing/unsupported into zero', () => {
    const fixture = load('fde15Fixture.json')
    const view = readActivity(fixture.world, fixture.events)
    const needs = byId(view, 1).needs
    expect(needs.map((need) => need.key)).toEqual([
      'satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing',
    ])
    expect(Object.fromEntries(needs.map((need) => [need.key, need.value]))).toEqual({
      satiety: 84, energy: 99, safety: 22, sociability: 88, comfort: 31, wellbeing: 62,
    })

    const unsupportedWorld = worldOf(fixture)
    delete (person(unsupportedWorld, 1).needs as Record<string, unknown>).satiety
    person(unsupportedWorld, 1).mappings = { satiety: 'unsupported' }
    const missing = byId(readActivity(unsupportedWorld, []), 1).needs.find((need) => need.key === 'satiety')
    expect(missing?.value).toBeNull()
    expect(missing?.mapping).toBe('unsupported')

    const absentWorld = worldOf(fixture)
    delete person(absentWorld, 1).needs
    const absent = byId(readActivity(absentWorld, []), 1).needs
    expect(absent.map((need) => need.value)).toEqual([null, null, null, null, null, null])
  })

  it('reads the last recorded production and maintenance blocks with tick, age and quantities', () => {
    const fixture = load('fde15Fixture.json')
    const view = readActivity(fixture.world, fixture.events)

    const production = view.latestProductionShortage
    expect(production?.kind).toBe('production')
    expect(production?.tick).toBe(15)
    expect(production?.ageTicks).toBe(0)
    expect(production?.stale).toBe(false)
    expect(production?.laterOutcome).toBeNull()
    expect(production?.scheduleId).toBe('generator')
    expect(production?.inputId).toBe('schedule:generator:15')
    expect(production?.reasons.map((reason) => reason.label)).toEqual(['maintenance: denied', 'input_shortage'])
    const shortage = production?.reasons.find((reason) => reason.tag === 'input_shortage')
    expect(shortage?.resourceId).toBe(3)
    expect(shortage?.quantities).toEqual([
      { field: 'needed', value: { kind: 'known', scaled: 1_000 } },
      { field: 'available', value: { kind: 'known', scaled: 0 } },
    ])

    const maintenance = view.latestMaintenanceShortage
    expect(maintenance?.kind).toBe('maintenance')
    expect(maintenance?.tick).toBe(12)
    expect(maintenance?.ageTicks).toBe(3)
    expect(maintenance?.stale).toBe(true)
    expect(maintenance?.laterOutcome).toBeNull()
    expect(maintenance?.scheduleId).toBe('overhaul')
    expect(maintenance?.reasons[0]?.tag).toBe('insufficient_stock')
    expect(maintenance?.reasons[0]?.resourceId).toBe(4)
    expect(maintenance?.reasons[0]?.quantities).toEqual([
      { field: 'needed', value: { kind: 'known', scaled: 2_000 } },
      { field: 'available', value: { kind: 'known', scaled: 1_000 } },
    ])
  })

  it('shows a later completion as recovery evidence instead of claiming a current shortage', () => {
    const fixture = load('maintenanceFixture.json')
    const view = readActivity(fixture.world, fixture.events)

    // Production blocked at tick 11, then completed at tick 12 for the same schedule.
    const production = view.latestProductionShortage
    expect(production?.tick).toBe(11)
    expect(production?.ageTicks).toBe(1)
    expect(production?.stale).toBe(true)
    expect(production?.laterOutcome?.kind).toBe('production_completed')
    expect(production?.laterOutcome?.tick).toBe(12)
    expect(production?.laterOutcome?.eventId).not.toBeNull()

    // Maintenance blocked at tick 8, then completed at tick 12 for the same schedule.
    const maintenance = view.latestMaintenanceShortage
    expect(maintenance?.tick).toBe(8)
    expect(maintenance?.ageTicks).toBe(4)
    expect(maintenance?.stale).toBe(true)
    expect(maintenance?.laterOutcome?.kind).toBe('maintenance_completed')
    expect(maintenance?.laterOutcome?.tick).toBe(12)
  })

  it('labels an outstanding remote contract as HOST DISPATCH until Stage 2', () => {
    const fixture = load('fde15Fixture.json')
    expect(readActivity(fixture.world, fixture.events).remoteContracts).toEqual([])

    const world = worldOf(fixture)
    const economy = world.economy as Record<string, unknown>
    const contracts = economy.contracts as Record<string, Record<string, unknown>>
    const contract = contracts['1']
    if (!contract) throw new Error('fde15 contract 1 missing')
    contract.route = { locations: [1, 2], duration: 2, capacity: 5_000, risk: 0, maximum_accepted_risk: 0 }
    contract.active = true
    contract.failed = false
    contract.failure_cause = null
    contract.pending_shipment = null

    // Location IDs are not account IDs, even when the numbers collide.
    const labels: ReplayLabels = {
      ...NO_LABELS,
      accounts: { '1': 'Generator Directorate', '2': 'Market Cooperative' },
    }
    const remote = readActivity(world, [], labels).remoteContracts
    expect(remote).toHaveLength(1)
    expect(remote[0]?.id).toBe(1)
    expect(remote[0]?.route).toEqual([1, 2])
    expect(remote[0]?.routeLocationLabels).toEqual(['Location 1', 'Location 2'])
    expect(remote[0]?.routeLocationLabels).not.toContain('Generator Directorate')
    expect(remote[0]?.outstanding).toBe(true)
    expect(remote[0]?.dispatch).toBe('host')
    expect(remote[0]?.dispatchLabel).toContain('HOST DISPATCH')
    expect(remote[0]?.dispatchLabel).toContain('does not arrange deliveries automatically')
  })

  it.each(['failed', 'suspended'])('does not advertise a %s remote contract as ready for dispatch', (status) => {
    const world = worldOf(load('fde15Fixture.json'))
    const economy = world.economy as Record<string, unknown>
    const contracts = economy.contracts as Record<string, Record<string, unknown>>
    const contract = contracts['1']!
    contract.route = { locations: [1, 2], duration: 2, capacity: 5000, risk: 0, maximum_accepted_risk: 0 }
    contract.active = true
    contract.failed = status === 'failed'
    contract.suspended = status === 'suspended'
    contract.pending_shipment = null
    const remote = readActivity(world, []).remoteContracts[0]!
    expect(remote.status).toBe(status)
    expect(remote.dispatch).toBe('blocked')
    expect(remote.dispatchLabel).toContain('operator review')
  })

  it('reports malformed receipts as partial evidence instead of a complete known zero', () => {
    const fixture = load('fde15Fixture.json')
    const world = worldOf(fixture)
    const receipts = world.receipts as unknown[]
    receipts.push({ transaction_id: 999, intent: { actor: 1 } }, 'not a receipt')
    const view = readActivity(world, [])
    expect(view.receiptsKnown).toBe(true)
    expect(view.receiptsComplete).toBe(false)
    expect(view.receiptsMalformed).toBe(2)
    expect(view.completedTotal).toBe(91)
    expect(view.notes).toContain(
      '2 receipt(s) could not be read; cumulative completed totals and distributions are partial.',
    )
    expect(byId(view, 1).completed.total).toBe(10)
  })

  it('preserves explicit replay labels and custom names, and reading or paging never mutates input', () => {
    const fixture = load('fde15Fixture.json')
    const before = JSON.stringify({ world: fixture.world, events: fixture.events })
    const labels: ReplayLabels = { ...NO_LABELS, people: { '1': 'Captain Vega' } }
    const view = readActivity(fixture.world, fixture.events, labels)
    expect(byId(view, 1).name).toBe('Captain Vega')
    // An unlabelled generated placeholder keeps the presentation alias.
    expect(byId(view, 2).name).toBe('Bruno Costa')

    const page = pageActivityPeople(view.people, 0, 3)
    expect(page.total).toBe(8)
    expect(page.pages).toBe(3)
    expect(page.entries.map((entry) => entry.id)).toEqual([1, 2, 3])
    pageActivityPeople(view.people, 2, 3)

    const after = JSON.stringify({ world: fixture.world, events: fixture.events })
    expect(after).toBe(before)
  })

  it('paginates the whole recorded population without imposing a simulated cap', () => {
    // Presentation pages exist only so the browser can render a long list; the
    // total is the recorded population, never a simulated population target.
    const people = Array.from({ length: 120 }, (_, index) => ({ id: index + 1 })) as unknown as readonly PersonActivityView[]
    const first = pageActivityPeople(people, 0, 10)
    const last = pageActivityPeople(people, 11, 10)
    expect(first.total).toBe(120)
    expect(first.pages).toBe(12)
    expect(first.entries).toHaveLength(10)
    expect(last.page).toBe(11)
    expect(last.entries.map((entry) => entry.id)).toEqual(
      Array.from({ length: 10 }, (_, index) => 111 + index),
    )
    // Out-of-range requests clamp instead of hiding or truncating the population.
    expect(pageActivityPeople(people, 99, 10).page).toBe(11)
  })
})
