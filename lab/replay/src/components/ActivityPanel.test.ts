import { readFileSync } from 'node:fs'

import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ActivityPanel from './ActivityPanel.vue'

/**
 * Server-rendered markup tests for the read-only daily-life panel. The Vitest
 * environment is `node` (no DOM and no @vue/test-utils), so these assert the
 * rendered branches; the projection itself is covered by activity.test.ts.
 * Fixtures are real runtime output and are only patched field-by-field.
 */
interface Snapshot {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function load(name: string): Snapshot {
  const path = new URL(`../model/${name}`, import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as Snapshot
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

function people(world: Record<string, unknown>): Record<string, Record<string, unknown>> {
  return world.people as Record<string, Record<string, unknown>>
}

async function render(
  world: unknown,
  events: readonly unknown[],
  props: Record<string, unknown> = {},
): Promise<string> {
  const app = createSSRApp({
    render: () => h(ActivityPanel, { world, events, quantityScale: 1_000, ...props }),
  })
  return renderToString(app)
}

describe('ActivityPanel rendering', () => {
  it('shows every person status, all six needs and cumulative receipt counts', async () => {
    const fixture = load('fde15Fixture.json')
    const html = await render(fixture.world, fixture.events)

    expect(html).toContain('Daily life — activities and needs')
    expect(html).toContain('8 recorded people')
    expect(html).toContain('data-person="1"')
    expect(html).toContain('Pending settlement')
    expect(html).toContain('data-status="pending"')
    expect(html).toContain('Completed this tick')
    expect(html).toContain('data-status="completed"')
    expect(html).toContain('Work')
    expect(html).toContain('action ID 3')

    for (const need of ['Satiety', 'Energy', 'Safety', 'Sociability', 'Comfort', 'Well-being'])
      expect(html).toContain(need)
    expect(html).toContain('84')
    expect(html).toContain('99')

    // Completed totals are world.receipts, not the partial event window.
    expect(html).toContain('Cumulative completed actions (world.receipts)')
    expect(html).toContain('91 recorded completed settlement(s)')
    expect(html).toContain('Completed (world.receipts): 10')
    expect(html).toContain('Rest 4')
    expect(html).toContain('Work 2')

    // Work is not movement.
    expect(html).not.toMatch(/walking/i)
  })

  it('keeps busy and unavailable distinct from failed', async () => {
    const fixture = load('fde15Fixture.json')
    const busy = await render(fixture.world, fixture.events)
    expect(busy).toContain('Busy — already engaged this tick (not a failure)')
    expect(busy).not.toContain('data-status="failed"')
    expect(busy).not.toContain('Action failed')

    const world = clone(fixture.world)
    people(world)[2]!.legal_status = { detained: { since: 7 } }
    const events = fixture.events
      .filter((entry) => {
        const event = entry as Record<string, unknown>
        return !(event.actor === 2 && (event.kind === 'decision' || event.kind === 'decision_skipped'))
      })
      .concat([{
        id: 99_001, tick: 15, actor: 2, kind: 'decision_skipped', rule_id: 'runtime.eligibility.v1',
        reason_code: 'ineligible', inputs: null, effects: [], caused_by: [], message: 'Actor unavailable',
      }])
    const custody = await render(world, events)
    expect(custody).toContain('Unavailable — in custody since tick 7')
    expect(custody).toContain('Unavailable — ineligible this tick (not a failure)')
    expect(custody).not.toContain('data-status="failed"')
    expect(custody).not.toContain('Action failed')
  })

  it('still reports cumulative totals and unknown decisions with an empty event window', async () => {
    const fixture = load('fde15Fixture.json')
    const html = await render(fixture.world, [])

    expect(html).toContain('91 recorded completed settlement(s)')
    expect(html).toContain('Completed (world.receipts): 10')
    expect(html).toContain('Unknown — no decision event for this person in the returned window')
    expect(html).toContain('No events were returned')
    // An absent decision is unknown, never a fabricated zero or a rejection.
    expect(html).not.toContain('Zero rejected candidates')
  })

  it('renders recorded suspension and transit without fabricating movement', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    people(world)[2]!.suspended_activity = {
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
    const html = await render(world, fixture.events)
    expect(html).toContain('data-status="suspended"')
    expect(html).toContain('Suspended · custody')
    expect(html).toContain('data-status="journey"')
    expect(html).toContain('Journey · R1 · 1 → 2 · in_transit')
    expect(html).toContain('ETA 18')
    expect(html).not.toMatch(/walking/i)
  })

  it('shows tick/age block evidence and labels remote dispatch as HOST DISPATCH', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const contracts = economy.contracts as Record<string, Record<string, unknown>>
    const contract = contracts['1']!
    contract.route = { locations: [1, 2], duration: 2, capacity: 5_000, risk: 0, maximum_accepted_risk: 0 }
    contract.active = true
    contract.failed = false
    contract.failure_cause = null
    contract.pending_shipment = null

    const labels = {
      accounts: { '1': 'Generator Directorate', '2': 'Market Cooperative' },
      resources: {}, people: {}, organizations: {},
    }
    const html = await render(world, fixture.events, { labels })
    expect(html).toContain('Last recorded production block (event window)')
    expect(html).toContain('generator')
    expect(html).toContain('last block tick 15')
    expect(html).toContain('age 0 tick(s)')
    expect(html).toContain('Resource 3')
    expect(html).toContain('Needed 1.000')
    expect(html).toContain('Available 0.000')
    expect(html).toContain('Last recorded maintenance block (event window)')
    expect(html).toContain('overhaul')
    expect(html).toContain('last block tick 12')
    expect(html).toContain('age 3 tick(s)')
    expect(html).toContain('insufficient_stock')
    expect(html).toContain('Resource 4')
    expect(html).toContain('Needed 2.000')
    expect(html).toContain('Available 1.000')

    expect(html).toContain('Remote contracts · host dispatch')
    expect(html).toContain('HOST DISPATCH')
    expect(html).toContain('Stage 2')
    // A route is a StockLocation path, never an account label.
    expect(html).toContain('Route 1 → 2 (Location 1 → Location 2)')
    expect(html).not.toContain('(Generator Directorate → Market Cooperative)')
  })

  it('shows a later completion as recovery evidence for a recorded block', async () => {
    const fixture = load('maintenanceFixture.json')
    const html = await render(fixture.world, fixture.events)
    expect(html).toContain('Later production_completed recorded at tick 12')
    expect(html).toContain('Later maintenance_completed recorded at tick 12')
    expect(html).toContain('the block is not necessarily current')
    expect(html).toContain('age 1 tick(s)')
    expect(html).toContain('age 4 tick(s)')
  })

  it('reports absent data as unknown rather than zero', async () => {
    const html = await render({}, [])
    expect(html).toContain('The World snapshot has no readable people collection')
    expect(html).toContain('Completed settlements unknown: no receipts collection was returned')
    expect(html).toContain('Unknown activity state')
    expect(html).toContain('0 recorded people')

    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    delete world.receipts
    const noReceipts = await render(world, fixture.events)
    expect(noReceipts).toContain('Completed (world.receipts): unknown')
    expect(noReceipts).toContain('no readable receipts collection')
    expect(noReceipts).not.toContain('Completed (world.receipts): 0')

    const malformedWorld = clone(fixture.world)
    ;(malformedWorld.receipts as unknown[]).push({ transaction_id: 999, intent: { actor: 1 } })
    const malformed = await render(malformedWorld, fixture.events)
    expect(malformed).toContain('1 malformed receipt(s) excluded, so totals are partial')
    expect(malformed).toContain('partial: malformed receipts excluded')
  })

  it('paginates the recorded population for display without a simulated cap', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const base = people(world)[1]!
    const population: Record<string, unknown> = {}
    for (let id = 1; id <= 25; id += 1) {
      population[String(id)] = { ...clone(base), id, name: `Person ${id}` }
    }
    world.people = population
    const html = await render(world, fixture.events)
    expect(html).toContain('25 recorded people')
    expect(html).toContain('Page 1 / 3')
    expect(html.match(/data-person=/g)?.length).toBe(10)
    expect(html).toContain('Pagination is presentation-only')
    expect(html).toContain('Previous page')
    expect(html).toContain('Next page')
  })
})
