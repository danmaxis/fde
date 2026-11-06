import { readFileSync } from 'node:fs'

import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import InstitutionsPanel from './InstitutionsPanel.vue'

/**
 * Server-rendered markup tests for the read-only institutions panel. The
 * Vitest environment is `node` (no DOM and no @vue/test-utils), so these assert
 * the rendered branches rather than simulated clicks; causal resolution itself
 * is covered by the projection tests. `fde15Fixture.json` is real runtime
 * output and is never edited.
 */
interface Fde15Fixture {
  readonly tick: number
  readonly world: Record<string, unknown>
  readonly events: readonly unknown[]
}

function loadFixture(): Fde15Fixture {
  const path = new URL('../model/fde15Fixture.json', import.meta.url)
  return JSON.parse(readFileSync(path, 'utf8')) as Fde15Fixture
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

async function render(
  world: unknown = loadFixture().world,
  events: readonly unknown[] = loadFixture().events,
  cursorTick: number | null = null,
  onlyAtCursor = false,
): Promise<string> {
  const app = createSSRApp({
    render: () => h(InstitutionsPanel, { world, events, cursorTick, onlyAtCursor }),
  })
  return renderToString(app)
}

function tickButtons(html: string): number {
  return (html.match(/class="tick-button"/g) ?? []).length
}

describe('InstitutionsPanel rendering', () => {
  it('renders every faction with governance, members and capacities', async () => {
    const html = await render()

    expect(html).toContain('Generator Directorate')
    expect(html).toContain('Market Cooperative')
    expect(html).toContain('District Court')
    expect(html).toContain('hierarchical')
    expect(html).toContain('decentralized')
    expect(html).toContain('local limit 10')
    expect(html).toContain('food_supply')
    expect(html).toContain('legal_staff')
    expect(html).toContain('Bruno Costa')
  })

  it('renders independents as their own group, not as members of a faction', async () => {
    const html = await render()
    expect(html).toContain('Independents · no membership')
    for (const name of ['Elisa Oliveira', 'Felipe Pereira', 'Gabriela Souza', 'Hugo Lima']) {
      expect(html).toContain(name)
    }
  })

  it('renders the restored titular as the active holder and the judge office', async () => {
    const html = await render()
    expect(html).toContain('Commander')
    expect(html).toContain('Judge')
    expect(html).toContain('Active holder: Ana Silva')
    expect(html).toContain('Active holder: Diego Santos')
    expect(html).toContain('Titular in post')
  })

  it('keeps the ended temporary service in history and out of the current acting list', async () => {
    const html = await render()
    expect(html).toContain('temporary_service_ended')
    expect(html).toContain('data-current="false"')
    expect(html).toContain('End reason: temporary_service_ended')
    expect(html).toContain('No current acting holder recorded.')
    expect(html).toContain('temporary: yes')
  })

  it('renders a suspended titular as still titular, distinct from removed', async () => {
    const fixture = loadFixture()
    const world = clone(fixture.world)
    const institutions = world.institutions as Record<string, unknown>
    const organizations = institutions.organizations as Record<string, Record<string, unknown>>
    const office = (organizations['1']!.offices as Array<Record<string, unknown>>)[0]!
    const titular = (office.titular as Array<Record<string, unknown>>)[0]!
    titular.suspended = true
    const acting = (office.acting as Array<Record<string, unknown>>)[0]!
    acting.end = null
    acting.end_reason = null

    const html = await render(world, [])
    expect(html).toContain('Titular suspended — acting cover')
    expect(html).toContain('Active holder: Bruno Costa')
    expect(html).toContain('suspended, still titular')
    expect(html).toContain('data-suspension="true"')
  })

  it('renders an unrecorded assignment flag as unknown, never as false', async () => {
    const fixture = loadFixture()
    const world = clone(fixture.world)
    const institutions = world.institutions as Record<string, unknown>
    const organizations = institutions.organizations as Record<string, Record<string, unknown>>
    const office = (organizations['1']!.offices as Array<Record<string, unknown>>)[0]!
    const titular = (office.titular as Array<Record<string, unknown>>)[0]!
    delete titular.suspended

    const html = await render(world, [])
    expect(html).toContain('suspended: unknown')
    expect(html).toContain('data-suspension="unknown"')
    expect(html).toContain('Status unknown')
  })

  it('renders custody as custody and reports guilt only from case findings', async () => {
    const fixture = loadFixture()
    const world = clone(fixture.world)
    const people = world.people as Record<string, Record<string, unknown>>
    people['1']!.legal_status = { detained: { since: 11 } }

    const html = await render(world, [])
    expect(html).toContain('data-kind="detained"')
    expect(html).toContain('In custody since tick 11')
    expect(html).toContain('data-kind="guilt-not_established"')
    expect(html).toContain('guilt not established')
    expect(html).not.toContain('guilt established')
  })

  it('reports unknown guilt for custody with no recorded finding', async () => {
    const fixture = loadFixture()
    const world = clone(fixture.world)
    const people = world.people as Record<string, Record<string, unknown>>
    people['2']!.legal_status = { detained: { since: 11 } }

    const html = await render(world, [])
    expect(html).toContain('data-kind="guilt-unknown"')
    expect(html).toContain('guilt unknown')
    expect(html).not.toContain('guilt established')
  })

  it('renders the case stage, allegation, finding and associated office', async () => {
    const html = await render()
    expect(html).toContain('fde15-innocence')
    expect(html).toContain('Allegation')
    expect(html).toContain('acquitted')
    expect(html).toContain('innocent')
    expect(html).toContain('Associated offices')
    // The office link is rendered with its name, not only its id.
    expect(html).toContain('Commander · Generator Directorate')
  })

  it('renders the legal order issuer, target, action and execution state', async () => {
    const html = await render()
    expect(html).toContain('Legal orders')
    expect(html).toContain('Issuer')
    expect(html).toContain('District Court')
    expect(html).toContain('Target')
    expect(html).toContain('custody')
    expect(html).toContain('Executed at tick 11')
    expect(html).toContain('data-status="executed"')
  })

  it('selects institution events through the existing causal flow', async () => {
    const html = await render()
    expect(html).toContain('Institution events')
    expect(html).toContain('justice_execute_order_applied')
    expect(html).toContain('Command Accepted')
    // Event 233 is present in the supplied window but outside this selection.
    expect(html).toContain('data-causal-status="external"')
    expect(html).toContain('event 233')
  })

  it('renders a causal parent missing from the supplied window as non-interactive', async () => {
    const fixture = loadFixture()
    const onlyEvents = fixture.events.filter(
      (event) => (event as Record<string, unknown>).id === 284,
    )
    const html = await render(loadFixture().world, onlyEvents)
    expect(html).toContain('data-causal-status="missing"')
    expect(html).toContain('not in the supplied event window')
  })

  it('renders explicit unknown notes for an unreadable world', async () => {
    const html = await render(null, [])
    expect(html).toContain('World snapshot is unreadable')
    expect(html).toContain('unknown rather than zero')
  })

  it('renders explicit unknown notes when the snapshot has no institutions', async () => {
    const fixture = loadFixture()
    const world = clone(fixture.world)
    delete world.institutions
    const html = await render(world, [])
    expect(html).toContain('records no institutions')
    expect(html).toContain('unknown, not empty')
  })
})

describe('InstitutionsPanel tick cursor', () => {
  it('marks filings and records recorded at the cursor, with tick buttons', async () => {
    const html = await render(loadFixture().world, loadFixture().events, 12)
    expect(html).toContain('at cursor')
    expect(html).toContain('data-cursor="true"')
    expect(html).toContain('>tick 12<')
    expect(html).toMatch(/<button[^>]*class="tick-button"[^>]*>tick 12<\/button>/)
  })

  it('marks an order issued and executed at their recorded ticks', async () => {
    const issued = await render(loadFixture().world, loadFixture().events, 9)
    expect(issued).toContain('data-cursor="true"')
    const executed = await render(loadFixture().world, loadFixture().events, 11)
    expect(executed).toContain('data-cursor="true"')
  })

  it('never marks an unknown tick and keeps the label tick unknown', async () => {
    const world = {
      institutions: {
        organizations: {
          '1': {
            id: 1,
            name: 'Org',
            governance: { policy: 'hierarchical' },
            members: [{ person: 1, joined: null, left: null }],
            offices: [],
            capacities: [],
          },
        },
      },
      people: {
        '1': { id: 1, name: 'Ana', life: 'alive', legal_status: 'free', relations: { membership: 1 } },
      },
      justice: {
        cases: { c1: { id: 'c1', subject: 1, filings: [{ stage: 'reported', tick: null }] } },
        effects: [],
        orders: [],
      },
    }
    const html = await render(world, [], 0)
    expect(html).toContain('tick unknown')
    expect(html).not.toContain('data-cursor="true"')
    expect(html).not.toContain('at cursor')
  })
})

describe('InstitutionsPanel only-at-cursor filter', () => {
  const fixture = loadFixture()
  const CURSOR = 9

  it('keeps the records at the cursor and hides the other ticks', async () => {
    const off = await render(fixture.world, fixture.events, CURSOR, false)
    const on = await render(fixture.world, fixture.events, CURSOR, true)
    expect(on).toContain(`Showing records recorded at tick ${CURSOR}`)
    // Every remaining tick-stamped record is the cursor tick: tick buttons only
    // exist on records, so the rendered count strictly drops when the filter
    // hides the other ticks.
    expect(tickButtons(on)).toBeGreaterThan(0)
    expect(tickButtons(on)).toBeLessThan(tickButtons(off))
    expect(on).not.toContain('>tick 1<')
  })

  it('says how many records with an unknown tick the filter hid', async () => {
    const on = await render(fixture.world, fixture.events, CURSOR, true)
    expect(on).toMatch(/\d+ records? with unknown tick hidden/)
  })

  it('keeps every record while the filter is off', async () => {
    const off = await render(fixture.world, fixture.events, CURSOR, false)
    expect(off).not.toContain('with unknown tick hidden')
    expect(tickButtons(off)).toBeGreaterThan(tickButtons(await render(fixture.world, fixture.events, CURSOR, true)))
  })
})
