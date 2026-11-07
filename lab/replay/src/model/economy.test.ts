import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

import {
  accountPage,
  ledgerPage,
  readEconomy,
  type EconomyAccountView,
  type EconomyView,
} from './economy'
import { resolveCausalParent } from './projections'
import type { ReplayLabels } from './replay'
import { createFixture } from './testFixture'

/**
 * `fde15Fixture.json`, `scheduledWorkFixture.json` and `maintenanceFixture.json`
 * are real runtime output: `{tick, world, events}`. They are read, never
 * edited, and are the wire contract these projections are asserted against.
 *
 * The economy projection is presentation-only: it reads balances, ledger rows,
 * recipes, contracts, holds, shipments and contract events exactly as recorded.
 * It never advances a tick, folds reserved stock into available stock, derives
 * stock from a feature/recipe or turns an absent field into zero.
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

function loadMain(): Snapshot {
  return load('fde15Fixture.json')
}

function loadScheduled(): Snapshot {
  return load('scheduledWorkFixture.json')
}

function loadMaintenance(): Snapshot {
  return load('maintenanceFixture.json')
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T
}

const NO_LABELS: ReplayLabels = {
  accounts: {},
  resources: {},
  people: {},
  organizations: {},
}

function read(): EconomyView {
  const fixture = loadMain()
  return readEconomy(fixture.world, NO_LABELS, fixture.events)
}

function account(view: EconomyView, id: number): EconomyAccountView {
  const found = view.groups.flatMap((group) => group.accounts).find((entry) => entry.id === id)
  if (!found) throw new Error(`account ${id} was not projected`)
  return found
}

function groupOf(view: EconomyView, id: number) {
  return view.groups.find((group) => group.accounts.some((entry) => entry.id === id))
}

describe('accounts, owners and grouping', () => {
  it('groups accounts by faction through the institutions projection and separates independents', () => {
    const view = read()
    expect(view.accountsKnown).toBe(true)
    expect(view.groups.map((group) => group.key)).toEqual([
      'faction:1',
      'faction:2',
      'faction:3',
      'independent',
    ])
    expect(view.groups.map((group) => group.label)).toEqual([
      'Generator Directorate',
      'Market Cooperative',
      'District Court',
      'Independent accounts · no membership',
    ])
    expect(view.groups.map((group) => group.accounts.map((entry) => entry.id))).toEqual([
      [1, 4, 5],
      [2, 6],
      [3, 7],
      [8, 9, 10, 11],
    ])
  })

  it('resolves an organization owner and a person owner to recorded names', () => {
    const view = read()
    const organization = account(view, 1)
    expect(organization.ownerKind).toBe('organization')
    expect(organization.ownerId).toBe(1)
    expect(organization.ownerLabel).toBe('Generator Directorate')
    expect(organization.affiliation).toBe('affiliated')
    expect(organization.organizationId).toBe(1)

    const person = account(view, 4)
    expect(person.ownerKind).toBe('person')
    expect(person.ownerId).toBe(1)
    expect(person.ownerLabel).toBe('Ana Silva')
    expect(person.affiliation).toBe('affiliated')
    expect(person.organizationLabel).toBe('Generator Directorate')
  })

  it('reports an unrecorded location as unknown, never as zero', () => {
    const view = read()
    // fde15 exports `location: null` on every account: unknown, not location 0.
    expect(account(view, 1).location).toBeNull()

    // Mutation check: a recorded location is projected verbatim.
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    accounts['1']!.location = 7
    expect(account(readEconomy(world, NO_LABELS, fixture.events), 1).location).toBe(7)
  })

  it('keeps an unrecorded membership unknown and out of the independent group', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const people = world.people as Record<string, Record<string, unknown>>
    delete people['7']!.relations

    const view = readEconomy(world, NO_LABELS, fixture.events)
    const unknown = account(view, 10)
    expect(unknown.affiliation).toBe('unknown')
    expect(unknown.organizationId).toBeNull()
    expect(groupOf(view, 10)!.kind).toBe('affiliation_unknown')
    expect(groupOf(view, 8)!.kind).toBe('independent')
  })

  it('keeps an owner kind this viewer does not name out of faction and independent groups', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    accounts['11']!.owner = { kind: 'asset', id: 3 }

    const view = readEconomy(world, NO_LABELS, fixture.events)
    const owner = account(view, 11)
    expect(owner.ownerKind).toBe('other')
    expect(owner.ownerRawKind).toBe('asset')
    expect(owner.ownerLabel).toBe('Owner kind asset')
    expect(groupOf(view, 11)!.kind).toBe('owner_not_recorded')
  })
})

describe('stock buckets', () => {
  it('reads every recorded bucket through the canonical quantity reader', () => {
    const view = read()
    const credits = account(view, 2).resources.find((resource) => resource.resourceId === 1)!
    expect(credits.resourceLabel).toBe('credits')
    expect(credits.balanceKnown).toBe(true)
    expect(credits.buckets.map((bucket) => [bucket.name, bucket.value])).toEqual([
      ['available', { kind: 'known', scaled: 761_000 }],
      ['reserved', { kind: 'known', scaled: 3_000 }],
      ['in_transit', { kind: 'known', scaled: 0 }],
      ['inaccessible', { kind: 'known', scaled: 0 }],
    ])
    // Integer sum of the recorded buckets, never float arithmetic.
    expect(credits.total).toEqual({ kind: 'known', scaled: 764_000 })
    expect(Number.isInteger((credits.total as { scaled: number }).scaled)).toBe(true)
  })

  it('keeps a recorded zero distinct from an absent bucket and from an absent resource', () => {
    const view = read()
    const credits = account(view, 2).resources.find((resource) => resource.resourceId === 1)!
    const inTransit = credits.buckets.find((bucket) => bucket.name === 'in_transit')!
    expect(inTransit.value).toEqual({ kind: 'known', scaled: 0 })
    expect(inTransit.state).toBe('known')
    expect(inTransit.recorded).toBe(true)
    expect(inTransit.zero).toBe(true)

    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    const balances = accounts['2']!.balances as Record<string, Record<string, unknown>>
    delete balances['1']!.inaccessible
    delete balances['2']

    const mutated = readEconomy(world, NO_LABELS, fixture.events)
    const mutatedCredits = account(mutated, 2).resources.find((resource) => resource.resourceId === 1)!
    const absentBucket = mutatedCredits.buckets.find((bucket) => bucket.name === 'inaccessible')!
    // Absent bucket: unknown and never a fabricated zero.
    expect(absentBucket.value).toEqual({ kind: 'unknown' })
    expect(absentBucket.recorded).toBe(false)
    expect(absentBucket.zero).toBe(false)
    expect(mutatedCredits.total).toEqual({ kind: 'unknown' })
    // Absent resource: no row at all, distinct from a zero balance.
    expect(account(mutated, 2).resources.map((resource) => resource.resourceId)).toEqual([1, 5])
  })

  it('exposes buckets this viewer does not name, and marks an unreadable value invalid', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    const balances = accounts['2']!.balances as Record<string, Record<string, unknown>>
    balances['1']!.available = 12.5
    balances['1']!.matured = 500

    const view = readEconomy(world, NO_LABELS, fixture.events)
    const credits = account(view, 2).resources.find((resource) => resource.resourceId === 1)!
    const available = credits.buckets.find((bucket) => bucket.name === 'available')!
    expect(available.state).toBe('invalid')
    expect(available.value).toEqual({ kind: 'invalid' })

    const extra = credits.buckets.find((bucket) => bucket.name === 'matured')!
    expect(extra.canonical).toBe(false)
    expect(extra.recorded).toBe(true)
    expect(extra.value).toEqual({ kind: 'known', scaled: 500 })
    // The shared balance reader keeps a total unknown when a bucket is unreadable.
    expect(credits.total).toEqual({ kind: 'unknown' })
  })

  it('reports an account with no balance rows as recorded none, not unknown', () => {
    const view = read()
    const empty = account(view, 3)
    expect(empty.balancesKnown).toBe(true)
    expect(empty.resources).toEqual([])
  })
})

describe('ledger by account', () => {
  it('lists the rows that touch the account, most recent first', () => {
    const view = read()
    const market = account(view, 2)
    expect(market.ledgerKnown).toBe(true)
    // 164 account touches across 101 distinct rows (bucket moves touch one account twice).
    expect(market.ledger).toHaveLength(101)
    expect(market.ledger[0]!.id).toBe(189)
    expect(market.ledger[0]!.tick).toBe(15)

    const ticks = market.ledger.map((row) => row.tick ?? -1)
    expect(ticks).toEqual([...ticks].sort((left, right) => right - left))
    for (let index = 1; index < market.ledger.length; index += 1) {
      const previous = market.ledger[index - 1]!
      const current = market.ledger[index]!
      if (previous.tick === current.tick) expect(previous.id).toBeGreaterThan(current.id)
    }
    // Every listed row actually touches this account.
    expect(
      market.ledger.every((row) => row.fromId === 2 || row.toId === 2),
    ).toBe(true)
  })

  it('projects movement, operation, cause, resource, quantity and tick verbatim', () => {
    const view = read()
    const source = account(view, 1).ledger.find((row) => row.id === 1)!
    expect(source.movement).toBe('source')
    expect(source.movementKind).toBe('source')
    expect(source.operation).toBe('initialization')
    expect(source.cause).toBe('absolute lab fuel opening stock')
    expect(source.resourceLabel).toBe('fuel')
    expect(source.quantity).toEqual({ kind: 'known', scaled: 3_000 })
    expect(source.tick).toBe(0)
    expect(source.fromId).toBeNull()
    expect(source.fromLabel).toBe('no source account')
    expect(source.toLabel).toBe('Account 1')

    const sink = account(view, 1).ledger.find((row) => row.id === 24)!
    expect(sink.movementKind).toBe('sink')
    expect(sink.toId).toBeNull()
    expect(sink.toLabel).toBe('no destination account')

    const transfer = account(view, 2).ledger.find((row) => row.id === 55)!
    expect(transfer.movementKind).toBe('transfer')
    expect(transfer.fromLabel).toBe('Account 1')
    expect(transfer.toLabel).toBe('Account 2')

    const bucket = account(view, 2).ledger.find((row) => row.id === 188)!
    expect(bucket.movement).toBe('bucket_movement')
    expect(bucket.movementKind).toBe('bucket')
    expect(bucket.fromId).toBe(2)
    expect(bucket.toId).toBe(2)
  })

  it('keeps an unrecognised movement or absent cause unknown instead of inventing one', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const ledger = economy.ledger as Array<Record<string, unknown>>
    const row = ledger.find((entry) => entry.id === 1)!
    row.movement = 'teleported'
    delete row.cause

    const view = readEconomy(world, NO_LABELS, fixture.events)
    const projected = account(view, 1).ledger.find((entry) => entry.id === 1)!
    expect(projected.movementKind).toBe('unknown')
    expect(projected.causeRecorded).toBe(false)
    expect(projected.cause).toBe('cause not recorded')
  })

  it('pages a busy account without truncating the recorded population', () => {
    const view = read()
    const market = account(view, 2)
    const first = ledgerPage(market, 0, 20)
    expect(first).toMatchObject({ total: 101, page: 0, pages: 6 })
    expect(first.rows).toHaveLength(20)
    expect(first.rows[0]!.id).toBe(189)

    const clamped = ledgerPage(market, 99, 20)
    expect(clamped.page).toBe(5)
    expect(clamped.total).toBe(101)
    expect(clamped.rows.map((row) => row.id)).toEqual([4])

    const full = ledgerPage(market, 0, 200)
    expect(full.rows).toHaveLength(101)
    expect(full.pages).toBe(1)
  })

  it('notes a missing ledger as unknown rather than an empty history', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    delete economy.ledger

    const view = readEconomy(world, NO_LABELS, fixture.events)
    expect(view.ledgerKnown).toBe(false)
    expect(account(view, 2).ledgerKnown).toBe(false)
    expect(account(view, 2).ledger).toEqual([])
    expect(view.notes.join(' ')).toMatch(/ledger/i)
  })
})

describe('production capacity', () => {
  it('reads a recipe with declared inputs, output capacity, labour and authority', () => {
    const view = read()
    expect(view.recipesKnown).toBe(true)
    const recipe = view.recipes[0]!
    expect(recipe.id).toBe(1)
    expect(recipe.source).toBe('lab_generator')
    expect(recipe.authority).toBe('fde')
    expect(recipe.accessRequired).toBe(true)
    expect(recipe.maintained).toBe(true)
    expect(recipe.outputResourceId).toBe(5)
    expect(recipe.outputLabel).toBe('power')
    expect(recipe.outputCapacity).toEqual({ kind: 'known', scaled: 5_000 })
    expect(recipe.laborCapacity).toEqual({ kind: 'known', scaled: 5_000 })
    expect(recipe.inputs).toEqual([
      { resourceId: 3, resourceLabel: 'fuel', quantity: { kind: 'known', scaled: 5_000 } },
    ])
  })

  it('shows recorded per-tick usage from the production journal without touching capacity', () => {
    const view = read()
    const recipe = view.recipes[0]!
    expect(recipe.usageKnown).toBe(true)
    expect(recipe.usage.map((usage) => usage.tick)).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ])
    expect(recipe.usage[0]).toMatchObject({
      tick: 1,
      receipts: 1,
      planned: { kind: 'known', scaled: 1_000 },
      completed: { kind: 'known', scaled: 1_000 },
      labor: { kind: 'known', scaled: 1_000 },
    })
    // Tick 4 was recorded as blocked: zero completed is a known zero, not unknown.
    expect(recipe.usage[3]).toMatchObject({
      tick: 4,
      receipts: 1,
      planned: { kind: 'known', scaled: 1_000 },
      completed: { kind: 'known', scaled: 0 },
      labor: { kind: 'known', scaled: 0 },
    })

    const recorded = recipe.usage.reduce(
      (total, usage) => total + (usage.completed.kind === 'known' ? usage.completed.scaled : 0),
      0,
    )
    expect(recorded).toBe(3_000)
    // Usage is journal evidence and is never folded back into declared capacity.
    expect(recipe.outputCapacity).toEqual({ kind: 'known', scaled: 5_000 })
    expect(recipe.laborCapacity).toEqual({ kind: 'known', scaled: 5_000 })
    expect(view.notes.join(' ')).toMatch(/capacity is a limit, not stock/i)
  })

  it('does not merge receipts for recipes the snapshot catalogue does not declare', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const journal = world.production_journal as Record<string, unknown>
    const receipts = journal.receipts as Array<Record<string, unknown>>
    const extra = clone(receipts[0]!)
    extra.sequence = 99
    extra.tick = 16
    const snapshot = extra.recipe_snapshot as Record<string, unknown>
    snapshot.id = 9
    receipts.push(extra)

    const view = readEconomy(world, NO_LABELS, fixture.events)
    expect(view.recipes).toHaveLength(1)
    expect(view.recipes[0]!.usage.map((usage) => usage.tick)).not.toContain(16)
    expect(view.notes.join(' ')).toMatch(/recipes not in this snapshot/i)
  })

  it('keeps an absent journal and an absent catalogue unknown, not zero', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    delete world.production_journal
    const withoutJournal = readEconomy(world, NO_LABELS, fixture.events)
    expect(withoutJournal.usageKnown).toBe(false)
    expect(withoutJournal.recipes[0]!.usageKnown).toBe(false)
    expect(withoutJournal.recipes[0]!.usage).toEqual([])
    expect(withoutJournal.notes.join(' ')).toMatch(/production journal/i)

    const worldWithoutRecipes = clone(fixture.world)
    const economy = worldWithoutRecipes.economy as Record<string, unknown>
    delete economy.recipes
    const withoutCatalogue = readEconomy(worldWithoutRecipes, NO_LABELS, fixture.events)
    expect(withoutCatalogue.recipesKnown).toBe(false)
    expect(withoutCatalogue.recipes).toEqual([])
    expect(withoutCatalogue.notes.join(' ')).toMatch(/recipe catalogue/i)
  })

  it('keeps an unrecorded capacity unknown rather than zero', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const recipes = economy.recipes as Record<string, Record<string, unknown>>
    delete recipes['1']!.output_capacity
    delete recipes['1']!.labor_capacity

    const view = readEconomy(world, NO_LABELS, fixture.events)
    const recipe = view.recipes[0]!
    expect(recipe.outputCapacity).toEqual({ kind: 'unknown' })
    expect(recipe.laborCapacity).toEqual({ kind: 'unknown' })
  })
})

describe('contracts, holds and logistics', () => {
  it('extends the existing contract projection with resource, holds and next period', () => {
    const view = read()
    expect(view.contractsKnown).toBe(true)
    const contract = view.contracts[0]!
    expect(contract.status).toBe('failed')
    expect(contract.failureCause).toBe('next_period_unfunded')
    expect(contract.nextPeriod).toBe(3)
    expect(contract.lastPaidPeriod).toBe(2)
    expect(contract.resourceLabel).toBe('power')
    expect(contract.holdsKnown).toBe(true)
    // fde15 records no goods or payment hold on the failed contract.
    expect(contract.holds.map((hold) => [hold.purpose, hold.reservationId, hold.standing])).toEqual([
      ['goods', null, null],
      ['payment', null, null],
    ])
  })

  it('shows a standing hold from the serialized reservation record', () => {
    const fixture = loadScheduled()
    const view = readEconomy(fixture.world, NO_LABELS, fixture.events)
    const contract = view.contracts[0]!
    expect(contract.holdsKnown).toBe(true)

    const goods = contract.holds.find((hold) => hold.purpose === 'goods')!
    expect(goods.reservationId).toBe(8)
    expect(goods.standing).toBe(true)
    expect(goods.accountId).toBe(1)
    expect(goods.resourceId).toBe(2)
    expect(goods.resourceLabel).toBe('food')
    expect(goods.quantity).toEqual({ kind: 'known', scaled: 1_000 })
    expect(goods.purposeText).toBe('contract_supply')

    const payment = contract.holds.find((hold) => hold.purpose === 'payment')!
    expect(payment.reservationId).toBe(9)
    expect(payment.standing).toBe(true)
    expect(payment.quantity).toEqual({ kind: 'known', scaled: 500 })
  })

  it('reports a hold that is no longer exported as not standing, never as a hold', () => {
    const fixture = loadScheduled()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const reservations = economy.reservations as Record<string, unknown>
    delete reservations['8']

    const contract = readEconomy(world, NO_LABELS, fixture.events).contracts[0]!
    const goods = contract.holds.find((hold) => hold.purpose === 'goods')!
    expect(goods.reservationId).toBe(8)
    expect(goods.standing).toBe(false)
    expect(goods.quantity).toEqual({ kind: 'unknown' })
  })

  it('keeps an absent reservations map unknown, not released', () => {
    const fixture = loadScheduled()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    delete economy.reservations

    const contract = readEconomy(world, NO_LABELS, fixture.events).contracts[0]!
    expect(contract.holdsKnown).toBe(false)
    expect(contract.holds[0]!.standing).toBeNull()
    expect(contract.holds[0]!.quantity).toEqual({ kind: 'unknown' })
  })

  it('extends the existing shipment projection with route, risk and timing', () => {
    const fixture = createFixture() as { frames: Array<{ world: Record<string, unknown> }> }
    const world = clone(fixture.frames[1]!.world)
    const labels: ReplayLabels = {
      accounts: { '1': 'Supplier worksite', '2': 'Guard depot' },
      resources: { '2': 'fuel' },
      people: {},
      organizations: {},
    }
    const view = readEconomy(world, labels, [])
    expect(view.shipmentsKnown).toBe(true)
    const shipment = view.shipments[0]!
    expect(shipment.status).toBe('in_transit')
    expect(shipment.fromLabel).toBe('Supplier worksite')
    expect(shipment.toLabel).toBe('Guard depot')
    expect(shipment.resourceLabel).toBe('fuel')
    expect(shipment.quantity).toEqual({ kind: 'known', scaled: 12_000 })
    expect(shipment.route).toEqual([1, 2])
    expect(shipment.routeLabels).toEqual(['Supplier worksite', 'Guard depot'])
    expect(shipment.routeRisk).toBe(10)
    expect(shipment.maximumAcceptedRisk).toBe(25)
    expect(shipment.routeCapacity).toEqual({ kind: 'known', scaled: 20_000 })
    expect(shipment.contractId).toBe(1)
    expect(shipment.contractPeriod).toBe(1)
    expect(shipment.dispatchedAt).toBe(2)
    expect(shipment.arrivalAt).toBe(12)
  })

  it('distinguishes recorded none from unknown logistics', () => {
    const fixture = loadMain()
    const view = readEconomy(fixture.world, NO_LABELS, fixture.events)
    expect(view.shipmentsKnown).toBe(true)
    expect(view.shipments).toEqual([])

    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    delete economy.shipments
    const unknown = readEconomy(world, NO_LABELS, fixture.events)
    expect(unknown.shipmentsKnown).toBe(false)
    expect(unknown.notes.join(' ')).toMatch(/shipments/i)
  })

  it('keeps an unrecorded route and timing absent instead of zero', () => {
    const fixture = createFixture() as { frames: Array<{ world: Record<string, unknown> }> }
    const world = clone(fixture.frames[1]!.world)
    const economy = world.economy as Record<string, unknown>
    const shipments = economy.shipments as Record<string, Record<string, unknown>>
    delete shipments['1']!.route
    delete shipments['1']!.dispatched_at
    delete shipments['1']!.arrival_at

    const shipment = readEconomy(world, NO_LABELS, []).shipments[0]!
    expect(shipment.route).toBeNull()
    expect(shipment.routeLabels).toEqual([])
    expect(shipment.dispatchedAt).toBeNull()
    expect(shipment.arrivalAt).toBeNull()
  })
})

describe('contract events and the existing causal flow', () => {
  it('lists every recorded contract event with period, cause and kind', () => {
    const view = read()
    expect(view.contractEventsKnown).toBe(true)
    expect(
      view.contractEvents.map((event) => [event.index, event.kind, event.contractId, event.period, event.tick]),
    ).toEqual([
      [0, 'created', 1, 1, 0],
      [1, 'settled', 1, 1, 4],
      [2, 'settled', 1, 2, 8],
      [3, 'failed', 1, 3, 8],
    ])
    expect(view.contractEvents[0]!.cause).toBe('contract_created')
    expect(view.contractEvents[3]!.cause).toBe('next_period_unfunded')
    expect(view.contractEvents[3]!.kindKnown).toBe(true)
  })

  it('links a ledger row and a contract event to the recorded event that wrote it', () => {
    const fixture = loadMain()
    const view = readEconomy(fixture.world, NO_LABELS, fixture.events)

    const consumption = account(view, 1).ledger.find((row) => row.id === 24)!
    expect(consumption.causalEventIds).toEqual([0])
    expect(resolveCausalParent(fixture.events, 0).status).toBe('scheduled')

    const delivery = account(view, 1).ledger.find((row) => row.id === 55)!
    expect(delivery.causalEventIds).toEqual([77])

    const settled = view.contractEvents[2]!
    expect(settled.causalEventIds).toEqual([179])
    expect(resolveCausalParent(fixture.events, 179).status).toBe('scheduled')
    // A creation event was never written by a recorded event delta.
    expect(view.contractEvents[0]!.causalEventIds).toEqual([])
  })

  it('resolves a host-command ledger parent as external, not as a scheduled event', () => {
    const fixture = loadMaintenance()
    const view = readEconomy(fixture.world, NO_LABELS, fixture.events)
    const resupply = account(view, 1).ledger.find((row) => row.id === 37)!
    expect(resupply.cause).toBe('host fuel resupply')
    expect(resupply.causalEventIds).toEqual([62])
    expect(resolveCausalParent(fixture.events, 62).status).toBe('external')
  })

  it('offers no causal parent when the supplied window does not contain it', () => {
    const fixture = loadMain()
    const view = readEconomy(fixture.world, NO_LABELS, [])
    const consumption = account(view, 1).ledger.find((row) => row.id === 24)!
    expect(consumption.causalEventIds).toEqual([])
    expect(view.contractEvents.every((event) => event.causalEventIds.length === 0)).toBe(true)
    expect(resolveCausalParent([], 0).status).toBe('missing')
  })

  it('keeps an unrecognised contract-event kind legible without claiming it', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const events = economy.contract_events as Array<Record<string, unknown>>
    events[1]!.kind = 'teleported'

    const view = readEconomy(world, NO_LABELS, fixture.events)
    expect(view.contractEvents[1]!.kind).toBe('teleported')
    expect(view.contractEvents[1]!.kindKnown).toBe(false)
  })

  it('notes a missing contract-event list as unknown, and reads recorded none otherwise', () => {
    const maintenance = loadMaintenance()
    const maintenanceView = readEconomy(maintenance.world, NO_LABELS, maintenance.events)
    expect(maintenanceView.contractEventsKnown).toBe(true)
    expect(maintenanceView.contractEvents).toEqual([])

    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    delete economy.contract_events
    const view = readEconomy(world, NO_LABELS, fixture.events)
    expect(view.contractEventsKnown).toBe(false)
    expect(view.notes.join(' ')).toMatch(/contract events/i)
  })
})

describe('account pagination for large populations', () => {
  it('pages a faction account list without truncating the recorded accounts', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    const economy = world.economy as Record<string, unknown>
    const accounts = economy.accounts as Record<string, Record<string, unknown>>
    const template = clone(accounts['1']!)
    for (let id = 100; id < 130; id += 1) {
      accounts[String(id)] = { ...clone(template), id }
    }

    const view = readEconomy(world, NO_LABELS, fixture.events)
    const faction = view.groups.find((group) => group.key === 'faction:1')!
    const first = accountPage(faction, 0, 10)
    expect(first.total).toBe(33)
    expect(first.pages).toBe(4)
    expect(first.accounts).toHaveLength(10)
    const last = accountPage(faction, 99, 10)
    expect(last.page).toBe(3)
    expect(last.accounts.map((entry) => entry.id)).toEqual([127, 128, 129])
    // Every account stays reachable: all pages together hold the whole group.
    const all = Array.from({ length: first.pages }, (_, page) => accountPage(faction, page, 10))
    expect(new Set(all.flatMap((page) => page.accounts.map((entry) => entry.id))).size).toBe(33)
  })
})

describe('unknown and empty are distinct', () => {
  it('degrades to unknown views with a note when the world is unreadable', () => {
    const view = readEconomy(null)
    expect(view.accountsKnown).toBe(false)
    expect(view.ledgerKnown).toBe(false)
    expect(view.recipesKnown).toBe(false)
    expect(view.contractsKnown).toBe(false)
    expect(view.shipmentsKnown).toBe(false)
    expect(view.contractEventsKnown).toBe(false)
    expect(view.groups).toEqual([])
    expect(view.notes.join(' ')).toMatch(/world snapshot/i)
  })

  it('notes a world with no economy instead of claiming empty accounts', () => {
    const fixture = loadMain()
    const world = clone(fixture.world)
    delete world.economy
    const view = readEconomy(world, NO_LABELS, fixture.events)
    expect(view.accountsKnown).toBe(false)
    expect(view.contractsKnown).toBe(false)
    expect(view.notes.join(' ')).toMatch(/no economy/i)
  })

  it('projects the snapshot without mutating it', () => {
    const fixture = loadMain()
    const before = JSON.stringify(fixture.world)
    readEconomy(fixture.world, NO_LABELS, fixture.events)
    expect(JSON.stringify(fixture.world)).toBe(before)
  })
})
