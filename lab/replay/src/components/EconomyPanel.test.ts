import { readFileSync } from 'node:fs'

import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import EconomyPanel from './EconomyPanel.vue'
import { createFixture } from '../model/testFixture'

/**
 * Server-rendered markup tests for the read-only economy panel. The Vitest
 * environment is `node` (no DOM and no @vue/test-utils), so these assert the
 * rendered branches rather than simulated clicks; causal resolution itself is
 * covered by the projection tests. All fixtures are real runtime output and are
 * never edited.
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

async function render(
  world: unknown = load('fde15Fixture.json').world,
  events: readonly unknown[] = load('fde15Fixture.json').events,
  quantityScale = 1_000,
  cursorTick: number | null = null,
  onlyAtCursor = false,
): Promise<string> {
  const app = createSSRApp({
    render: () => h(EconomyPanel, { world, events, quantityScale, cursorTick, onlyAtCursor }),
  })
  return renderToString(app)
}

const cursorWorld = {
  economy: {
    accounts: {
      '1': { id: 1, owner: { kind: 'organization', id: 1 }, balances: {}, location: null },
    },
    ledger: [
      { id: 7, tick: 3, movement: 'source', operation: 'production', cause: 'test', quantity: 1_000, resource: 1, from: null, to: 1 },
      { id: 8, tick: null, movement: 'source', operation: 'production', cause: 'test', quantity: 1_000, resource: 1, from: null, to: 1 },
    ],
    catalogue: {},
    contracts: {},
    reservations: {},
    shipments: [],
    recipes: {},
    contract_events: [],
  },
}

describe('EconomyPanel accounts', () => {
  it('renders one group per faction plus the independents', async () => {
    const html = await render()
    expect(html).toContain('Generator Directorate')
    expect(html).toContain('Market Cooperative')
    expect(html).toContain('District Court')
    expect(html).toContain('Independent accounts · no membership')
    expect(html).toContain('Account 4')
    expect(html).toContain('Ana Silva')
  })

  it('renders every recorded balance bucket with the canonical quantity formatting', async () => {
    const html = await render()
    expect(html).toContain('761.000')
    expect(html).toContain('3.000')
    expect(html).toContain('796.000')
    // Bucket labels are the recorded names, humanised for display.
    expect(html).toContain('Available')
    expect(html).toContain('Reserved')
    expect(html).toContain('In transit')
    expect(html).toContain('Inaccessible')
  })

  it('renders a known zero as a formatted zero, distinct from unknown', async () => {
    const html = await render()
    // Account 2 / credits records in_transit and inaccessible as real zeros.
    expect(html).toContain('data-bucket="in_transit" data-state="known"')
    expect(html).toContain('known zero')
    // Account 1 / spare parts records available 1.000 and fuel 0.000.
    expect(html).toContain('0.000')
  })

  it('renders an absent bucket as unknown and never as zero', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    const balances = accounts['2']!.balances as Record<string, Record<string, unknown>>
    delete balances['1']!.inaccessible

    const html = await render(world, fixture.events)
    expect(html).toContain('data-bucket="inaccessible" data-state="unknown"')
    expect(html).toContain('unknown, not zero')
  })

  it('paginates a large faction account list without truncating it', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    const template = clone(accounts['1']!)
    for (let id = 100; id < 130; id += 1) accounts[String(id)] = { ...clone(template), id }

    const html = await render(world, fixture.events)
    // 3 recorded accounts plus 30 generated ones, 25 per presentation page.
    expect(html).toContain('33 accounts · page 1 / 2')
    expect(html).toContain('data-account="1"')
    expect(html).not.toContain('data-account="129"')
  })

  it('renders an unrecorded location and owner kind without inventing values', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    accounts['11']!.owner = { kind: 'asset', id: 3 }

    const html = await render(world, fixture.events)
    expect(html).toContain('location not recorded')
    expect(html).toContain('Owner kind asset')
    expect(html).toContain('Owner not recorded as a person or organization')
  })
})

describe('EconomyPanel ledger', () => {
  it('renders the ledger per account with movement, operation, cause, quantity and tick', async () => {
    const html = await render()
    expect(html).toContain('Ledger · most recent first')
    expect(html).toContain('Source')
    expect(html).toContain('Sink')
    expect(html).toContain('Bucket movement')
    expect(html).toContain('initialization')
    expect(html).toContain('absolute lab fuel opening stock')
    expect(html).toContain('3.000 fuel')
  })

  it('paginates each account ledger through the shared pageCollection', async () => {
    const html = await render()
    // Account 2 holds 101 recorded rows: 6 pages of 20, page 1 shown first.
    expect(html).toContain('101 recorded entr')
    expect(html).toContain('page 1 / 6')
    expect(html).toContain('data-ledger-row="189"')
    // Row 4 only fits on the last page, so it is not rendered on page 1.
    expect(html).not.toContain('data-ledger-row="4"')
  })

  it('renders a ledger row cause link through the existing causal flow', async () => {
    const html = await render()
    expect(html).toContain('data-causal-status="scheduled"')
    expect(html).toContain('event 77')
  })

  it('renders a causal parent outside the scheduled-work rules as external', async () => {
    const fixture = load('maintenanceFixture.json')
    const html = await render(fixture.world, fixture.events)
    expect(html).toContain('data-causal-status="external"')
    // Ledger row 57 was written by the host command event 105, not a rule event.
    expect(html).toContain('data-ledger-row="57"')
    expect(html).toContain('event 105')
  })

  it('renders the absence of a causal event honestly', async () => {
    const fixture = load('fde15Fixture.json')
    const html = await render(fixture.world, [])
    expect(html).toContain('No causal event recorded in the supplied window')
  })

  it('notes a missing ledger instead of showing an empty history', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    delete economy.ledger
    const html = await render(world, fixture.events)
    expect(html).toContain('records no economy ledger')
    expect(html).toContain('unknown, not zero')
  })
})

describe('EconomyPanel production capacity', () => {
  it('renders recipe inputs, output capacity, labour capacity and authority', async () => {
    const html = await render()
    expect(html).toContain('Production capacity')
    expect(html).toContain('lab_generator')
    expect(html).toContain('fde')
    expect(html).toContain('5.000')
    expect(html).toContain('Output capacity')
    expect(html).toContain('Labour capacity')
    expect(html).toContain('Input 1')
  })

  it('renders recorded per-tick usage separately from declared capacity', async () => {
    const html = await render()
    expect(html).toContain('tick 1')
    expect(html).toContain('tick 4')
    expect(html).toContain('planned')
    expect(html).toContain('completed')
    expect(html).toContain('A declared capacity is a limit, not stock')
  })

  it('notes an absent production journal as unknown usage', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    delete world.production_journal
    const html = await render(world, fixture.events)
    expect(html).toContain('records no production journal')
    expect(html).toContain('usage is unknown')
  })
})

describe('EconomyPanel contracts and logistics', () => {
  it('renders the contract status, next period and failure cause', async () => {
    const html = await render()
    expect(html).toContain('Contracts · holds, period and failure')
    expect(html).toContain('Failed')
    expect(html).toContain('next_period_unfunded')
    expect(html).toContain('Next period')
  })

  it('renders standing holds from the serialized reservation record', async () => {
    const scheduled = load('scheduledWorkFixture.json')
    const html = await render(scheduled.world, scheduled.events)
    expect(html).toContain('contract_supply')
    expect(html).toContain('1.000')
    expect(html).toContain('standing')

    const main = await render()
    expect(main).toContain('no hold recorded')
  })

  it('renders recorded none for logistics, distinct from unknown', async () => {
    const html = await render()
    expect(html).toContain('No shipment is recorded in this snapshot (none recorded)')

    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    delete economy.shipments
    const unknown = await render(world, fixture.events)
    expect(unknown).toContain('Logistics not recorded in this snapshot (unknown, not none)')
  })

  it('renders a shipment route and timing from the extended projection', async () => {
    const fixture = createFixture() as { frames: Array<{ world: Record<string, unknown> }> }
    const html = await render(clone(fixture.frames[1]!.world), [])
    expect(html).toContain('route 1 → 2')
    expect(html).toContain('dispatched tick 2')
    expect(html).toContain('arrival tick 12')
    expect(html).toContain('In transit')
    expect(html).toContain('20.000')
  })

  it('renders contract events with their recorded causal event', async () => {
    const html = await render()
    expect(html).toContain('Contract events')
    expect(html).toContain('next_period_unfunded')
    expect(html).toContain('data-causal-status="scheduled"')
  })

  it('renders no contract event as recorded none for the shortage laboratory', async () => {
    const fixture = load('maintenanceFixture.json')
    const html = await render(fixture.world, fixture.events)
    expect(html).toContain('No contract event is recorded in this snapshot (none recorded)')
  })
})

describe('EconomyPanel unknown states', () => {
  it('renders explicit unknown notes for an unreadable world', async () => {
    const html = await render(null, [])
    expect(html).toContain('World snapshot is unreadable')
    expect(html).toContain('unknown rather than zero')
  })

  it('renders explicit unknown notes for a world with no economy', async () => {
    const fixture = load('fde15Fixture.json')
    const world = clone(fixture.world)
    delete world.economy
    const html = await render(world, fixture.events)
    expect(html).toContain('records no economy')
    expect(html).toContain('unknown, not empty')
  })
})

describe('EconomyPanel only-at-cursor filter', () => {
  it('keeps only ledger rows recorded at the cursor, before pagination', async () => {
    const html = await render(cursorWorld, [], 1_000, 3, true)
    expect(html).toContain('data-ledger-row="7"')
    // The unknown-tick row is hidden by the filter, not silently marked as tick 0.
    expect(html).not.toContain('data-ledger-row="8"')
  })

  it('says how many records with an unknown tick the filter hid', async () => {
    const html = await render(cursorWorld, [], 1_000, 3, true)
    expect(html).toContain('1 record with unknown tick hidden')
  })

  it('renders every recorded row while the filter is off', async () => {
    const html = await render(cursorWorld, [], 1_000, 3, false)
    expect(html).toContain('data-ledger-row="7"')
    expect(html).toContain('data-ledger-row="8"')
    expect(html).not.toContain('with unknown tick hidden')
  })
})

describe('EconomyPanel tick cursor', () => {
  it('marks the ledger row recorded at the cursor with visible text and an outline', async () => {
    const html = await render(cursorWorld, [], 1_000, 3)
    expect(html).toContain('data-ledger-row="7"')
    expect(html).toContain('data-cursor="true"')
    expect(html).toContain('at cursor')
    // The tick label itself is a button that sets the shared cursor.
    expect(html).toContain('>tick 3<')
    expect(html).toMatch(/<button[^>]*class="tick-button"[^>]*>tick 3<\/button>/)
  })

  it('never marks a record whose tick is unknown, and labels it tick unknown', async () => {
    const html = await render(cursorWorld, [], 1_000, 0)
    expect(html).toContain('tick unknown')
    expect(html).not.toContain('data-cursor="true"')
    expect(html).not.toContain('at cursor')
  })
})
