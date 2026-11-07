/**
 * Real loopback server + Chromium acceptance of the connected FDE-15 laboratory.
 *
 * The browser only requests audited host commands. Every assertion about an
 * outcome reads the rendered panels (or the server snapshot for IDs, ticks and
 * conserved balances). A journey, a remote supply contract and its delayed
 * delivery are declared through the Host controls; the runtime decides and
 * records what happened.
 *
 * This script never invents a route, account, escrow or balance: the route is a
 * host observation between the fixture's declared logical places, and the
 * contract uses the fixture's own account/payment/route records. The existing
 * scarcity/custody/cover/innocence/restoration story is preserved.
 *
 * It is deliberately explicit about server capability. A server that does not
 * publish the connected spatial FDE-15 fixture is PENDING, never a pass.
 */
const assert = require('node:assert/strict')
const fs = require('node:fs')
const net = require('node:net')
const os = require('node:os')
const path = require('node:path')
const { spawn, spawnSync } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')
const { openGroup, openTab } = require('./tab-nav.cjs')

const SEED = 1517
const POPULATION = 8
const CASE = 'fde15-case'
const ROUTE_ID = 'fde15:corridor:market-generator'

class PendingError extends Error {}

function pending(reason) {
  throw new PendingError(reason)
}

async function freePort() {
  const listener = net.createServer()
  await new Promise((resolve, reject) => {
    listener.once('error', reject)
    listener.listen(0, '127.0.0.1', resolve)
  })
  const port = listener.address().port
  await new Promise((resolve) => listener.close(resolve))
  return port
}

async function eventually(read, predicate, description, timeout = 20000) {
  const deadline = Date.now() + timeout
  let last
  while (Date.now() < deadline) {
    try { last = await read(); if (predicate(last)) return last } catch { /* bounded startup/reconnect */ }
    await delay(50)
  }
  throw new Error(`Timed out: ${description}; last=${JSON.stringify(last)}`)
}

function buildUi(directory) {
  const build = spawnSync('npx', ['vite', 'build', '--outDir', directory, '--emptyOutDir'],
    { cwd: path.resolve(__dirname, '..'), encoding: 'utf8', timeout: 180000 })
  assert.equal(build.status, 0, `UI build failed: ${build.stdout}${build.stderr}`)
}

function accountById(state, id) {
  return state.world.economy.accounts[String(id)]
}

function accountsOwnedBy(state, kind, id) {
  return Object.values(state.world.economy.accounts)
    .filter((account) => account.owner?.kind === kind && account.owner?.id === id)
}

function balance(account, resource) {
  assert.ok(account, 'account must exist')
  return account.balances?.[String(resource)] ?? { available: 0, reserved: 0, in_transit: 0, inaccessible: 0 }
}

function resourceId(state, name) {
  const resources = state.world.economy.catalogue?.resources ?? []
  const resource = resources.find((entry) => entry.name === name)
  assert.ok(resource, `catalogue must declare ${name}`)
  return resource.id
}

function insertionOrder(state) {
  const contracts = Object.values(state.world.economy.contracts)
  const initial = contracts.find((contract) => contract.route !== null && contract.payment_account !== null)
  if (!initial) pending('server does not publish the spatial FDE-15 remote contract (route and escrow absent)')
  return initial
}

async function main() {
  const root = path.resolve(__dirname, '../../..')
  const serverPath = process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server')
  if (!fs.existsSync(serverPath)) {
    pending(`no connected-laboratory server binary at ${serverPath}; set FDE_SERVER when F2 integration exists`)
  }
  let temporary
  let staticRoot = process.env.FDE_STATIC_ROOT && path.resolve(process.env.FDE_STATIC_ROOT)
  if (!staticRoot) {
    temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'fde-connected-ui-'))
    staticRoot = temporary
    buildUi(staticRoot)
  }
  const port = await freePort()
  const server = spawn(serverPath, [
    '--port', String(port), '--seed', String(SEED), '--population', String(POPULATION),
    '--laboratory-kind', 'fde15', '--static-root', staticRoot,
  ], { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  let errors = ''
  server.stderr.setEncoding('utf8')
  server.stderr.on('data', (data) => { errors += data })
  let launchError
  server.on('error', (error) => { launchError = error })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => {
    if (launchError) throw launchError
    const result = await fetch(`${origin}/api/v1/simulation/state`)
    assert.equal(result.status, 200)
    return result.json()
  }
  let browser
  let page
  const pageErrors = []
  const posts = []
  const gets = []
  const responses = []
  try {
    await eventually(state, (value) => value.tick === 0, 'listener startup')
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    page = await browser.newPage({ viewport: { width: 1280, height: 1900 } })
    page.on('pageerror', (error) => pageErrors.push(String(error)))
    page.on('request', (request) => {
      if (request.method() === 'POST') posts.push({ url: request.url().replace(origin, ''), body: request.postData() })
      else if (request.method() === 'GET' && request.url().includes('/api/v1/events')) {
        gets.push(request.url().replace(origin, ''))
      }
    })
    page.on('response', (response) => {
      if (response.request().method() === 'POST') responses.push(`${response.status()} ${response.url().replace(origin, '')}`)
    })
    await page.goto(`${origin}/?mode=live`)
    // The live shell shows one tab at a time: the reset fields live in Debug's
    // Runtime menu. Open both before the first field is filled.
    await page.getByRole('tab', { name: 'Debug', exact: true }).click()
    await page.locator('#panel-debug').waitFor({ state: 'visible' })
    await page.getByRole('button', { name: /Runtime options/ }).click()
    await page.getByLabel('Reset seed (0–4294967295)').waitFor({ state: 'visible' })
    // The host-command controls live behind their own Debug disclosure now.
    await openGroup(page, 'Host commands')

    const institutions = page.locator('section[aria-labelledby="institutions-heading"]')
    const economy = page.locator('section[aria-labelledby="economy-heading"]')
    const hostList = page.getByRole('list', { name: 'Host commands' })
    // textContent, not innerText: the panels style labels with CSS uppercase.
    const read = (locator) => locator.evaluate((element) => element.textContent.replace(/\s+/g, ' '))
    const ready = () => eventually(
      async () => page.getByRole('button', { name: '+1 tick', exact: true }).isEnabled(), Boolean, 'controls ready')
    const sent = (route) => posts.filter((post) => post.url.endsWith(route))
    // The live client disables every control during a background resnapshot (2 s poll, SSE), so a
    // click can land on a control that has just been disabled and never dispatch. Re-click only while
    // no request was issued: a request that left the browser is never repeated.
    const press = async (locator, route) => {
      const before = sent(route).length
      for (let attempt = 0; attempt < 8; attempt++) {
        await locator.click()
        const deadline = Date.now() + 1500
        while (Date.now() < deadline && sent(route).length === before) await delay(25)
        if (sent(route).length > before) return sent(route).at(-1)
      }
      throw new Error(`No ${route} request was issued after repeated clicks`)
    }
    // A re-render can reset a field between fill and click; confirm it stuck before pressing.
    const setField = async (locator, value, select = false) => {
      for (let attempt = 0; attempt < 8; attempt++) {
        if (select) await locator.selectOption(value); else await locator.fill(value)
        await delay(150)
        if (await locator.inputValue() === value) return
      }
      throw new Error(`Field did not keep ${value}`)
    }
    const commandStates = async () => hostList.locator('li').evaluateAll(
      (items) => items.map((item) => ({ state: item.getAttribute('data-state'), text: item.textContent })))
    const lastCommand = async () => (await commandStates()).at(-1)

    // Reset through the UI to the FDE-15 kind: a fresh spatial instance at tick zero.
    await ready()
    const beforeReset = await state()
    await setField(page.getByLabel('Reset seed (0–4294967295)'), String(SEED))
    await setField(page.getByLabel('Reset population'), String(POPULATION))
    await setField(page.getByLabel('Reset laboratory kind'), 'fde15', true)
    await page.getByRole('button', { name: 'Reset…', exact: true }).click()
    const resetPost = await press(page.getByRole('button', { name: 'Confirm reset', exact: true }), '/reset')
    assert.match(resetPost.body, /"seed":1517,"population":8,"kind":"fde15"/)
    const fresh = await eventually(state, (value) => value.instance_id !== beforeReset.instance_id, 'reset instance')
    assert.equal(fresh.scenario.id, 'laboratory-fde15')
    assert.equal(fresh.tick, 0)
    await ready()

    // D4: the preset catalogue is runtime metadata. Selecting a laboratory draft
    // only drafts the pending audited revision; it must submit nothing.
    await openTab(page, 'Debug')
    const tuningGroup = await openGroup(page, 'Scenario tuning')
    const presetGroup = tuningGroup.getByRole('group', { name: 'Validated presets' })
    await presetGroup.waitFor({ state: 'visible', timeout: 15000 })
    const builtInPreset = presetGroup.locator('[data-preset="defaults"]')
    assert.match(await read(builtInPreset), /Built-in/)
    const draftPreset = presetGroup.locator('[data-preset="demanding-work"]')
    assert.match(await read(draftPreset), /Laboratory draft/)
    assert.match(await read(draftPreset), /Working burns/i)
    const mutationsBeforePreset = posts.length
    await draftPreset.getByRole('button', { name: 'Demanding work', exact: true }).click()
    const pendingPreset = tuningGroup.locator('section[aria-labelledby="tuning-pending-heading"]')
    await pendingPreset.waitFor({ state: 'visible', timeout: 10000 })
    const pendingText = await read(pendingPreset)
    assert.match(pendingText, /Pending revision \d+/)
    const pendingRow = pendingPreset.locator('[data-diff="needs.activity_decay.working.satiety"]')
    assert.equal(await pendingRow.count(), 1, 'the selected draft shows its pending satiety change')
    assert.deepEqual((await pendingRow.locator('td').allTextContents()).map((text) => text.trim()),
      ['0', '2'], 'the pending diff reads applied 0 to drafted 2')
    assert.equal(posts.length, mutationsBeforePreset, 'selecting a preset must not queue a revision')

    // Capability gate: an older server without the connected fixture is PENDING, not a pass.
    const map = fresh.scenario.map
    const facilities = map?.facilities ?? []
    const expectedFacilities = { 'generator-directorate': 1, 'market-cooperative': 2, 'district-court': 3 }
    const connected = map?.width === 24 && map?.height === 24 && map?.quadrant_size === 32 &&
      Object.entries(expectedFacilities).every(([id, region]) =>
        facilities.some((facility) => facility.id === id && facility.region === region))
    if (!connected) pending('server does not publish the connected three-facility FDE-15 geometry')
    // The map is the main element of the Map tab; institutions live on their own tab.
    await openTab(page, 'Map')
    const positions = fresh.world.movement?.positions ?? {}
    if (positions['1']?.known_at !== 1 || positions['3']?.known_at !== 2 || positions['4']?.known_at !== 3) {
      pending('server does not publish spatial FDE-15 initial positions for the fixture cast')
    }
    await page.waitForSelector('canvas')
    await openTab(page, 'Institutions')
    assert.match(await read(institutions), /Generator Directorate/)
    assert.match(await read(institutions), /Market Cooperative/)
    assert.match(await read(institutions), /District Court/)

    // Map navigation is presentation only: zero mutation requests, unchanged canonical hash.
    const hashBeforeNavigation = (await state()).state_hash
    const mutationsBeforeNavigation = posts.length
    await openTab(page, 'Map')
    await page.getByRole('button', { name: 'Quadrant', exact: true }).click()
    await page.getByLabel('Map region').fill('2')
    await page.getByRole('button', { name: 'World map', exact: true }).click()
    await delay(200)
    assert.equal(posts.length, mutationsBeforeNavigation, 'map navigation must not emit a mutation request')
    assert.equal((await state()).state_hash, hashBeforeNavigation, 'map navigation must not mutate canonical state')

    const generatorAccount = accountsOwnedBy(await state(), 'organization', 1).find((account) => account.location === 1)
    const marketAccount = accountsOwnedBy(await state(), 'organization', 2).find((account) => account.location === 2)
    const fuel = resourceId(await state(), 'fuel')
    const parts = resourceId(await state(), 'spare parts')
    assert.ok(generatorAccount, 'fixture publishes the generator account at location 1')
    assert.ok(marketAccount, 'fixture publishes the market account at location 2')

    const nextTick = async () => (await state()).tick + 1
    const stepOne = async () => {
      const tick = (await state()).tick
      assert.match((await press(page.getByRole('button', { name: '+1 tick', exact: true }), '/step')).body, /"ticks":1\b/)
      await eventually(state, (value) => value.tick === tick + 1, `tick ${tick + 1}`)
      await ready()
    }
    // Host command fields live on the Debug tab; open it once before using them.
    await openTab(page, 'Debug')
    await openGroup(page, 'Host commands')
    const queueRoute = async (json) => {
      const count = (await commandStates()).length
      await setField(page.getByLabel('Route observation (JSON)'), json)
      const post = await press(page.getByRole('button', { name: 'Queue route observation', exact: true }), '/command')
      await eventually(commandStates, (items) => items.length === count + 1, 'route accepted')
      await ready()
      return post
    }
    const queueContract = async (json) => {
      const count = (await commandStates()).length
      await setField(page.getByLabel('Remote contract input (JSON)'), json)
      const post = await press(page.getByRole('button', { name: 'Queue remote contract input', exact: true }), '/command')
      await eventually(commandStates, (items) => items.length === count + 1, 'contract accepted')
      await ready()
      return post
    }
    const startTravel = async (actor, useObservedHelper = false) => {
      await setField(page.getByLabel('Travel actor (ID)'), String(actor))
      if (useObservedHelper) {
        const requests = posts.length
        await page.getByRole('button', { name: 'Use observed route ID', exact: true }).click()
        assert.equal(posts.length, requests, 'the local route-ID helper must not send a mutation')
        assert.equal(await page.getByLabel('Travel route ID').inputValue(), ROUTE_ID)
      } else {
        await setField(page.getByLabel('Travel route ID'), ROUTE_ID)
      }
      const count = (await commandStates()).length
      const post = await press(page.getByRole('button', { name: 'Start travel', exact: true }), '/command')
      await eventually(commandStates, (items) => items.length === count + 1, 'travel accepted')
      await ready()
      return post
    }
    const lastApplied = async (label) => {
      await eventually(commandStates, (items) => items.at(-1)?.state !== 'accepted', `${label} left acceptance`)
      return lastCommand()
    }

    // One host-declared refresh of the fixture's real market -> generator corridor. The fixture
    // route itself is the authoritative geometry; authored evidence uses a safe finite expiry.
    assert.ok((await state()).world.movement.routes[ROUTE_ID], 'F2 fixture publishes the market -> generator corridor')
    const routeTick = (await state()).tick
    await queueRoute(JSON.stringify({
      input_id: `ui-route-${routeTick}`, route_id: ROUTE_ID, from: 2, to: 1, path: [2, 1], duration: 1,
      costs: [], fees: [], status: 'open', schema_version: 1,
      observed_at: routeTick + 1, expires_at: routeTick + 24,
      source: 'connected-laboratory-smoke', proof: 'map:market-generator',
    }))
    await stepOne()
    assert.equal((await lastApplied('route')).state, 'applied')

    // Travel uses the just-observed route; the helper copies only the host-declared ID.
    await startTravel(3, true)
    await stepOne()
    await eventually(commandStates, (items) =>
      items.some((item) => item.text.includes('start travel person 3') && item.state === 'applied'), 'travel applied')

    // Remote supply: create a second contract using the fixture's own accounts, escrow, route and
    // resources. Quantities stay within the currently available balances, never invented.
    const atCreate = (await state()).tick
    const atCreateState = await state()
    const initialContract = insertionOrder(atCreateState)
    const escrowAccount = accountById(atCreateState, initialContract.payment_account)
    const liveGenerator = accountById(atCreateState, generatorAccount.id)
    const availablePower = balance(liveGenerator, initialContract.resource).available
    const availableEscrow = balance(escrowAccount, initialContract.payment_resource).available
    assert.ok(availablePower >= 1000, `fixture must leave routed power available (has ${availablePower})`)
    assert.ok(availableEscrow >= 4000, `fixture must leave escrow credits available (has ${availableEscrow})`)
    const quantity = Math.min(1000, availablePower)
    const wage = Math.min(4000, availableEscrow)
    const expectedContract = (await state()).world.economy.next_contract
    const evidence = {
      route: initialContract.route,
      claims: initialContract.capacity_claims,
      availability: 'open',
      expires_at: atCreate + 24,
    }
    const createInput = {
      input_id: `ui-remote-create-${atCreate}`, observed_at: atCreate + 1,
      source: 'connected-laboratory-smoke', proof: 'authorized:remote-supply',
      command: {
        kind: 'create_remote',
        customer_by: marketAccount.owner, provider_by: generatorAccount.owner,
        customer: initialContract.customer, provider: initialContract.provider, escrow: initialContract.payment_account,
        resource: initialContract.resource, payment_resource: initialContract.payment_resource,
        quantity_per_period: quantity, wage_per_period: wage, period_ticks: initialContract.period_ticks,
        evidence,
      },
    }
    const earlyDispatch = {
      input_id: `ui-dispatch-too-early-${atCreate}`, observed_at: atCreate + 1,
      source: 'connected-laboratory-smoke', proof: 'authorized:dispatch',
      command: { kind: 'dispatch_period', contract: expectedContract, evidence },
    }
    await queueContract(JSON.stringify(createInput))
    await queueContract(JSON.stringify(earlyDispatch))
    let deliberateRejection = 0
    await stepOne()
    let commands = await commandStates()
    const created = commands.find((item) => item.text.includes('contract create_remote'))
    assert.equal(created?.state, 'applied', 'created contract is applied')
    // The next command was accepted but the runtime refused it: no automatic retry, no shipment.
    const rejected = commands.find((item) => item.text.includes('dispatch_period'))
    assert.equal(rejected?.state, 'rejected', 'early dispatch is rejected by the runtime')
    assert.match(rejected.text, /Rejected by runtime/)
    deliberateRejection = 1
    const rejectedSnapshot = await state()
    const createdContract = rejectedSnapshot.world.economy.contracts[String(expectedContract)]
    assert.equal(createdContract?.quantity_per_period, quantity)
    assert.equal(createdContract?.wage_per_period, wage)
    assert.equal(createdContract?.active, true)
    assert.equal(rejectedSnapshot.world.economy.contracts[String(expectedContract)].pending_shipment, null,
      'a rejected dispatch creates no shipment')
    assert.ok(Object.values(rejectedSnapshot.world.economy.shipments).every((shipment) => shipment.contract !== expectedContract),
      'the rejected dispatch left no shipment for the new contract')

    // The journey arrives in the same tick the contract is created; arrival is exactly once.
    const arrived = await state()
    const journeyEvents = arrived.events.filter((event) => event.kind === 'journey_arrived')
    assert.equal(journeyEvents.length, 1, 'exactly one confirmed journey arrival')
    assert.equal(arrived.world.movement.positions['3']?.known_at, 1, 'the steward is at the generator site')
    assert.equal(arrived.world.movement.active_journeys['3'], undefined)
    commands = await commandStates()
    assert.ok(commands.some((item) => item.text.includes('start travel person 3') && item.state === 'applied'))

    // A valid dispatch of the fixture's own contract 1 only at its next period boundary; arrival is
    // scheduler-owned. The just-created contract 2 proves the create consumer without replacing the
    // fixture's authoritative supply record.
    const dispatchTick = (await state()).tick
    const dispatchedContract = (await state()).world.economy.contracts[String(initialContract.id)]
    assert.ok(dispatchedContract, 'fixture contract is recorded')
    const dispatchInput = {
      input_id: `ui-remote-dispatch-${dispatchTick}`, observed_at: dispatchTick + 1,
      source: 'connected-laboratory-smoke', proof: 'authorized:dispatch',
      command: {
        kind: 'dispatch_period', contract: initialContract.id,
        evidence: { route: dispatchedContract.route, claims: dispatchedContract.capacity_claims,
          availability: 'open', expires_at: dispatchTick + 24 },
      },
    }
    await queueContract(JSON.stringify(dispatchInput))
    await stepOne()
    assert.equal((await lastApplied('contract dispatch')).state, 'applied')
    const inTransit = await state()
    const shipmentId = (await state()).world.economy.contracts[String(initialContract.id)].pending_shipment
    assert.ok(shipmentId, 'dispatch records a pending shipment')
    const shipment = inTransit.world.economy.shipments[String(shipmentId)]
    assert.equal(shipment?.status, 'in_transit')
    assert.equal(shipment?.arrival_at, inTransit.tick + 1, 'route duration delays the delivery')

    const beforeDelivery = await state()
    await stepOne()
    await eventually(async () => (await state()).world.economy.shipments[String(shipmentId)]?.status, (status) => status === 'delivered',
      'scheduled delivery')
    const delivered = await state()
    const customerBefore = accountById(beforeDelivery, dispatchedContract.customer)
    const customerAfter = accountById(delivered, dispatchedContract.customer)
    const providerBefore = accountById(beforeDelivery, dispatchedContract.provider)
    const providerAfter = accountById(delivered, dispatchedContract.provider)
    const escrowBefore = accountById(beforeDelivery, dispatchedContract.payment_account)
    const escrowAfter = accountById(delivered, dispatchedContract.payment_account)
    assert.equal(balance(customerAfter, dispatchedContract.resource).available -
      balance(customerBefore, dispatchedContract.resource).available, dispatchedContract.quantity_per_period,
      'delivered power is conserved to the customer')
    assert.equal(balance(providerAfter, dispatchedContract.payment_resource).available -
      balance(providerBefore, dispatchedContract.payment_resource).available, dispatchedContract.wage_per_period,
      'wage is conserved to the provider')
    assert.equal(balance(escrowAfter, dispatchedContract.payment_resource).available,
      balance(escrowBefore, dispatchedContract.payment_resource).available, 'escrow available funds are unchanged')
    assert.equal(balance(escrowAfter, dispatchedContract.payment_resource).reserved,
      balance(escrowBefore, dispatchedContract.payment_resource).reserved - dispatchedContract.wage_per_period,
      'the escrow hold is consumed once')

    // Causal parents: acceptance -> applied -> scheduled arrival.
    const dispatchPost = posts.filter((post) => post.url.endsWith('/command'))
      .map((post) => JSON.parse(post.body))
      .filter((body) => body.payload?.input?.input_id === dispatchInput.input_id).at(-1)
    assert.ok(dispatchPost, 'dispatch request was sent once')
    const accepted = delivered.events.find((event) => event.kind === 'command_accepted' &&
      event.inputs?.command_id === dispatchPost.request_id)
    assert.ok(accepted, 'dispatch acceptance is recorded')
    const applied = delivered.events.find((event) => event.kind === 'command_applied' &&
      Array.isArray(event.caused_by) && event.caused_by.includes(accepted.id))
    assert.ok(applied, 'applied dispatch cites its acceptance')
    const arrivalEvent = delivered.events.find((event) => event.kind === 'contract_shipment_arrived' &&
      Array.isArray(event.caused_by) && event.caused_by.includes(applied.id))
    assert.ok(arrivalEvent, 'scheduled arrival cites the applied dispatch')
    assert.equal(arrivalEvent.inputs?.shipment, shipmentId)
    assert.ok((arrivalEvent.effects ?? []).length > 0, 'arrival records its economic effects')

    // Visible economic outcome in the read-only Economy panel (no inference from stock).
    const scaledText = (value) => `${Math.trunc(value / 1000)}.${String(value % 1000).padStart(3, '0')}`
    await openTab(page, 'Economy')
    const economyText = await read(economy)
    const deliveryRow = economy.locator('[data-ledger-row]', { hasText: 'shipment_arrival' })
    assert.ok(await deliveryRow.count() >= 1, 'delivery ledger row is visible')
    assert.match(await read(deliveryRow.first()), new RegExp(`${scaledText(dispatchedContract.quantity_per_period)} power`))
    const paymentRow = economy.locator('[data-ledger-row]', { hasText: 'remote_contract_payment' })
    assert.ok(await paymentRow.count() >= 1, 'escrow payment ledger row is visible')
    assert.match(await read(paymentRow.first()), new RegExp(`${scaledText(dispatchedContract.wage_per_period)} credits`))
    assert.match(economyText, /Delivered/i)

    // Preserved scarcity, custody/cover, case, innocence, restoration and resupply story.
    const scarceTick = (await state()).tick
    if (scarceTick < 8) {
      await setField(page.getByLabel('Ticks (1–100)'), String(8 - scarceTick))
      await press(page.getByRole('button', { name: '+N ticks', exact: true }), '/step')
      await eventually(state, (value) => value.tick >= 8, 'scarcity window')
      await ready()
    }
    assert.ok((await state()).events.some((event) => event.kind === 'production_blocked'), 'scarcity blocked production')
    // The autonomy correction has landed: the connected fixture no longer declares itself
    // host-driven, so require real recorded autonomous decisions instead of passing on a fixture
    // with no decisions at all.
    const decisions = (await state()).events.filter((event) => event.kind === 'decision')
    assert.ok(decisions.length > 0, 'autonomous actors record real scoped decisions')
    assert.ok(decisions.every((event) => typeof event.actor === 'number'), 'each decision names its actor')

    // Queue one justice input through the raw box; wait until the UI shows it accepted.
    const queueJustice = async (id, command, observedAt) => {
      await openTab(page, 'Debug')
      await openGroup(page, 'Host commands')
      const count = (await commandStates()).length
      const input = { input_id: id, observed_at: observedAt ?? await nextTick(), source: 'host',
        proof: `confirmed:${id}`, command }
      await setField(page.getByLabel('Justice input (JSON)'), JSON.stringify(input))
      const sentPost = await press(page.getByRole('button', { name: 'Queue justice input', exact: true }), '/command')
      assert.equal(JSON.parse(sentPost.body).payload.input.input_id, id)
      await eventually(commandStates, (items) => items.length === count + 1, `${id} accepted`)
      await ready()
    }
    const issueTick = (await state()).tick
    await queueJustice('custody-order', { kind: 'issue_order', issuer: 3, target: 1, action: 'custody',
      jurisdiction: 'district', expiry: null })
    let last = await lastCommand()
    assert.equal(last.state, 'accepted')
    assert.match(last.text, /Accepted — awaiting runtime audit/)
    assert.doesNotMatch(last.text, /Applied by runtime/)
    assert.equal((await state()).tick, issueTick, 'enqueue never advances the tick')
    await stepOne()
    await eventually(commandStates, (items) => items.at(-1)?.state === 'applied', 'custody order applied')
    const order = (await state()).world.justice.orders.at(-1).id

    assert.equal(await institutions.locator('.chip[data-kind="detained"]').count(), 0)
    assert.doesNotMatch(await read(institutions), /In custody/i)
    await queueJustice('custody-execution', { kind: 'execute_order', order_id: order, target: 1,
      action: 'custody', executor: 3, confirmation: 'confirmed' })
    await stepOne()
    await eventually(commandStates, (items) => items.at(-1)?.state === 'applied', 'custody executed')
    await openTab(page, 'Institutions')
    const detainedText = await read(institutions)
    assert.ok(await institutions.locator('.chip[data-kind="detained"]').count() >= 1, 'the commander is shown detained')
    assert.match(detainedText, /In custody since tick/i)
    assert.match(detainedText, /suspended, still titular/)
    assert.match(detainedText, /Acting/)
    assert.match(detainedText, /temporary service/)
    assert.doesNotMatch(detainedText, /guilt established/, 'custody is never rendered as guilt')

    await stepOne()
    const at = await nextTick()
    const transition = (to) => ({ kind: 'transition', case_id: CASE, to, authority: 3 })
    const inputs = [
      ['case-enqueue', { kind: 'enqueue_case', case: { id: CASE, subject: 1, jurisdiction: 'district',
        allegation: CASE, stage: 'observed', opened: at, stage_since: at, appeal_pending: false, deadline: null,
        evidence: [], filings: [], outcome: null, reputation_delta: 0 } }],
      ['case-offices', { kind: 'associate_offices', case_id: CASE, organization: 1, offices: [1] }],
      ['case-reported', transition('reported')],
      ['case-investigating', transition('investigating')],
      ['case-evidence', { kind: 'add_evidence', case_id: CASE, evidence: { id: 'host-record-1', allegation: CASE,
        polarity: 'inculpatory', origin: 'host-record', source: null, reliability: 90, accessible: true,
        admissible: true, tick: at } }],
      ['case-accused', transition('accused')],
      ['case-hearing', transition('hearing')],
    ]
    for (const [id, command] of inputs) await queueJustice(id, command, at)
    await stepOne()
    await eventually(state, (value) => value.world.justice.cases[CASE]?.stage === 'hearing', 'case at hearing')
    const afterCase = await commandStates()
    assert.ok(afterCase.slice(-inputs.length).every((item) => item.state === 'applied'),
      'every case input was applied by the runtime')

    await queueJustice('case-finding', { kind: 'record_finding', case_id: CASE, authority: 3, finding: 'innocent' })
    await stepOne()
    await eventually(commandStates, (items) => items.at(-1)?.state === 'applied', 'finding applied')

    const resupplyTick = await nextTick()
    const preResupplyCount = (await commandStates()).length
    await openTab(page, 'Debug')
    await openGroup(page, 'Host commands')
    await setField(page.getByLabel('Status person'), '1', true)
    const released = await press(page.getByRole('button', { name: 'Queue release', exact: true }), '/command')
    assert.equal(JSON.parse(released.body).payload.observation.change, 'released')
    await eventually(commandStates, (items) => items.at(-1)?.text.includes('released person 1 at tick ' + resupplyTick),
      'release accepted')
    await ready()
    const resupply = async (resource, amount, cause) => {
      await openTab(page, 'Debug')
      await openGroup(page, 'Host commands')
      await setField(page.getByLabel('Resupply account (ID)'), String(generatorAccount.id))
      await setField(page.getByLabel('Resupply resource (ID)'), String(resource))
      await setField(page.getByLabel('Resupply amount (whole units)'), amount)
      await setField(page.getByLabel('Resupply cause'), cause)
      const count = (await commandStates()).length
      const sentPost = await press(page.getByRole('button', { name: 'Queue resupply', exact: true }), '/command')
      assert.deepEqual(JSON.parse(sentPost.body).payload,
        { kind: 'inject', account: generatorAccount.id, resource, amount: Number(amount) * 1000, cause })
      await eventually(commandStates, (items) => items.length === count + 1, `${cause} accepted`)
      await ready()
    }
    await resupply(fuel, '5', 'host fuel resupply')
    await resupply(parts, '10', 'host parts resupply')
    await stepOne()
    const afterResupply = await commandStates()
    assert.ok(afterResupply.slice(preResupplyCount).every((item) => item.state === 'applied'),
      'release and both resupplies were applied by the runtime')

    // Post-resupply production: supplies apply after production, and a covered generator stays
    // denied until its next maintenance period, so step until a completed run is actually recorded.
    const recoveryTick = (await state()).tick
    let postResupplyProduction = null
    for (let attempt = 0; attempt < 4 && postResupplyProduction === null; attempt++) {
      await stepOne()
      postResupplyProduction = (await state()).events.find(
        (event) => event.kind === 'production_completed' && event.tick > recoveryTick) ?? null
    }
    assert.ok(postResupplyProduction, 'production resumes after the host resupply and maintenance period')

    await openTab(page, 'Institutions')
    const restored = await read(institutions)
    assert.doesNotMatch(restored, /suspended, still titular/, 'the commander is restored')
    assert.equal(await institutions.locator('.chip[data-kind="detained"]').count(), 0, 'nobody is shown in custody')
    assert.match(restored, /innocent/)
    assert.match(restored, /guilt not established/)
    assert.doesNotMatch(restored, /guilt established/)
    const ended = institutions.locator('li[data-current="false"]', { hasText: 'ended' })
    assert.ok(await ended.count() >= 1, 'the deputy temporary service is ended and kept in history')
    assert.match(await read(ended.first()), /temporary: yes/i)

    // D1: event history is read back through GET only and never mutates state.
    const historyBefore = await state()
    const mutationsBeforeHistory = posts.length
    await openTab(page, 'Events')
    const olderButton = page.locator('button[data-history="older"]')
    await olderButton.waitFor({ state: 'visible' })
    await olderButton.click({ force: true })
    const olderNote = await eventually(async () => page.locator('.older__note').innerText(),
      (text) => /older records? loaded|retains no older record/.test(text), 'older events read')
    const olderRows = await page.locator('.timeline__row').count()
    const historyTotals = (await state()).scenario.event_window
    if (historyTotals.omitted > 0) {
      assert.match(olderNote, /older records? loaded/i,
        'omitted history is really loaded, not reported as absent')
      assert.ok(olderRows > historyTotals.limit, 'the timeline holds more rows than the snapshot window')
    }
    const historyActor = historyBefore.events.find((event) => typeof event.actor === 'number')?.actor
    if (Number.isSafeInteger(historyActor)) {
      await openTab(page, 'Map')
      await page.getByLabel('Inspect person').selectOption(String(historyActor))
      const inspectorHistory = page.locator('section[aria-labelledby="inspector-history-heading"]')
      await inspectorHistory.waitFor({ state: 'visible', timeout: 10000 })
      await eventually(async () => inspectorHistory.innerText(),
        (text) => /recorded events? name this person/.test(text), 'person history read')
      assert.match(await inspectorHistory.innerText(), /recorded events? name this person/)
    }
    assert.ok(gets.some((url) => url.includes('before=')), 'older pages use the before cursor')
    assert.ok(gets.some((url) => url.includes('actor=')), 'the inspector history uses the actor filter')
    assert.equal(posts.length, mutationsBeforeHistory, 'reading history must not submit a mutation')
    const historyAfter = await state()
    assert.equal(historyAfter.state_hash, historyBefore.state_hash, 'reading history must not change the hash')
    assert.equal(historyAfter.state_version, historyBefore.state_version,
      'reading history must not change the state version')

    assert.deepEqual(pageErrors, [])
    // The audited command list lives on the Debug tab.
    await openTab(page, 'Debug')
    const commandPosts = posts.filter((post) => post.url.endsWith('/command'))
    assert.equal(commandPosts.length, (await commandStates()).length, 'each queued command was sent exactly once')
    console.log(JSON.stringify({ status: 'PASS', scenario: fresh.scenario.id, map: { width: map.width, height: map.height,
      facilities: facilities.length }, journey_arrived_once: true, created_contract: expectedContract,
      dispatched_contract: initialContract.id,
      delayed_delivery_tick: delivered.tick, conserved_power: dispatchedContract.quantity_per_period,
      conserved_wage: dispatchedContract.wage_per_period,
      rejected_commands: deliberateRejection,
      autonomous_decisions: decisions.length,
      post_resupply_production: true, final_tick: (await state()).tick,
      map_navigation_mutations: 0, history_gets: gets.length, page_errors: pageErrors }))
  } catch (error) {
    if (error instanceof PendingError) throw error
    if (page) {
      console.error(JSON.stringify({ browser_failure: String(error).slice(0, 700), page_errors: pageErrors,
        post_responses: responses.slice(-8),
        server_tick: await state().then((value) => `${value.tick} v${value.state_version}`).catch(() => 'unavailable'),
        controls: await page.getByRole('region', { name: 'Live runtime controls' }).innerText().catch(() => 'unavailable'),
        alerts: await page.getByRole('alert').allTextContents().catch(() => []),
        commands: await page.getByRole('list', { name: 'Host commands' }).innerText().catch(() => 'none') }))
      if (process.env.FDE_SCREENSHOT) await page.screenshot({ path: `${process.env.FDE_SCREENSHOT}.failure.png`, fullPage: true }).catch(() => {})
    }
    throw error
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null && !launchError) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(6000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (temporary) fs.rmSync(temporary, { recursive: true, force: true })
    if (errors && process.env.FDE_VERBOSE) process.stderr.write(errors)
  }
  return 0
}

main().then((code) => { process.exitCode = code }).catch((error) => {
  if (error instanceof PendingError) {
    console.error(JSON.stringify({ status: 'PENDING', reason: error.message,
      note: 'no browser pass is claimed against a server without the connected FDE-15 fixture and command subset' }))
    process.exitCode = 3
  } else {
    console.error(error)
    process.exitCode = 1
  }
})
