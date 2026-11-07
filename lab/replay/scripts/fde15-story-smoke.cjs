/**
 * Real loopback server + Chromium acceptance of the FDE-15 story driven only
 * through the Host controls: scarcity, custody and cover, a case, an innocent
 * finding, release and resupply. The browser requests; the runtime decides, and
 * every assertion about the outcome reads the rendered Institutions/Economy
 * panels (plus the server snapshot only to look up IDs and the current tick).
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

async function eventually(read, predicate, description, timeout = 15000) {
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

async function main() {
  const root = path.resolve(__dirname, '../../..')
  // The tracked dist/ is never rebuilt by a test; build the current sources aside.
  let temporary
  let staticRoot = process.env.FDE_STATIC_ROOT && path.resolve(process.env.FDE_STATIC_ROOT)
  if (!staticRoot) {
    temporary = fs.mkdtempSync(path.join(os.tmpdir(), 'fde15-story-ui-'))
    staticRoot = temporary
    buildUi(staticRoot)
  }
  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'), [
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
  const responses = []
  try {
    await eventually(state, (value) => value.tick === 0, 'listener startup')
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    page = await browser.newPage({ viewport: { width: 1280, height: 1600 } })
    const posts = []
    page.on('pageerror', (error) => pageErrors.push(String(error)))
    page.on('request', (request) => {
      if (request.method() === 'POST') posts.push({ url: request.url().replace(origin, ''), body: request.postData() })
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
    // The live client disables every control during a background resnapshot (2 s poll, SSE), so a
    // click can land on a control that has just been disabled and never dispatch. Re-click only while
    // no request was issued: a request that left the browser is never repeated.
    const press = async (locator, route) => {
      const sent = () => posts.filter((post) => post.url.endsWith(route)).length
      const before = sent()
      for (let attempt = 0; attempt < 8; attempt++) {
        await locator.click()
        const deadline = Date.now() + 1500
        while (Date.now() < deadline && sent() === before) await delay(25)
        if (sent() > before) return posts.filter((post) => post.url.endsWith(route)).at(-1)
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

    // Reset through the UI to the FDE-15 kind: a fresh instance at tick zero.
    await ready()
    const before = await state()
    await setField(page.getByLabel('Reset seed (0–4294967295)'), String(SEED))
    await setField(page.getByLabel('Reset population'), String(POPULATION))
    await setField(page.getByLabel('Reset laboratory kind'), 'fde15', true)
    await page.getByRole('button', { name: 'Reset…', exact: true }).click()
    const confirm = page.getByRole('button', { name: 'Confirm reset', exact: true })
    const resetPost = await press(confirm, '/reset')
    assert.match(resetPost.body, /"seed":1517,"population":8,"kind":"fde15"/)
    const fresh = await eventually(state, (value) => value.instance_id !== before.instance_id, 'reset instance')
    assert.equal(fresh.scenario.id, 'laboratory-fde15')
    assert.equal(fresh.tick, 0)
    await ready()

    // Scarcity: eight ticks drain the absolute fuel stock.
    await setField(page.getByLabel('Ticks (1–100)'), '8')
    assert.match((await press(page.getByRole('button', { name: '+N ticks', exact: true }), '/step')).body, /"ticks":8\b/)
    const scarce = await eventually(state, (value) => value.tick === 8, 'eight ticks')
    assert.ok(scarce.events.some((event) => event.kind === 'production_blocked'), 'scarcity blocked production')
    await ready()

    const nextTick = async () => (await state()).tick + 1
    const stepOne = async () => {
      const tick = (await state()).tick
      assert.match((await press(page.getByRole('button', { name: '+1 tick', exact: true }), '/step')).body, /"ticks":1\b/)
      await eventually(state, (value) => value.tick === tick + 1, `tick ${tick + 1}`)
      await ready()
    }
    // Queue one justice input through the raw box; wait until the UI shows it accepted.
    const queueJustice = async (id, command, observedAt) => {
      const count = (await commandStates()).length
      const input = { input_id: id, observed_at: observedAt ?? await nextTick(), source: 'host',
        proof: `confirmed:${id}`, command }
      await setField(page.getByLabel('Justice input (JSON)'), JSON.stringify(input))
      const sent = await press(page.getByRole('button', { name: 'Queue justice input', exact: true }), '/command')
      assert.equal(JSON.parse(sent.body).payload.input.input_id, id)
      await eventually(commandStates, (items) => items.length === count + 1, `${id} accepted`)
      await ready()
    }
    const lastCommand = async () => (await commandStates()).at(-1)

    // The court issues a custody order. Accepted is queued, never applied.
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
    last = await lastCommand()
    assert.match(last.text, /Applied by runtime at tick/)
    const order = (await state()).world.justice.orders.at(-1).id

    // Issuing is not executing: the commander is not detained yet.
    assert.equal(await institutions.locator('.chip[data-kind="detained"]').count(), 0)
    assert.doesNotMatch(await read(institutions), /In custody/i)
    await queueJustice('custody-execution', { kind: 'execute_order', order_id: order, target: 1,
      action: 'custody', executor: 3, confirmation: 'confirmed' })
    await stepOne()
    await eventually(commandStates, (items) => items.at(-1)?.state === 'applied', 'custody executed')
    const detainedText = await read(institutions)
    assert.ok(await institutions.locator('.chip[data-kind="detained"]').count() >= 1, 'the commander is shown detained')
    assert.match(detainedText, /In custody since tick/i)
    assert.match(detainedText, /suspended, still titular/)
    assert.match(detainedText, /Acting/)
    assert.match(detainedText, /temporary service/)
    assert.doesNotMatch(detainedText, /guilt established/, 'custody is never rendered as guilt')

    // The judge must be idle, so the case opens one tick after custody.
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
    assert.equal((await commandStates()).filter((item) => item.state === 'applied').length, 2 + inputs.length)

    // Proven innocence, then release and resupply, all as audited requests.
    await queueJustice('case-finding', { kind: 'record_finding', case_id: CASE, authority: 3, finding: 'innocent' })
    await stepOne()
    await eventually(commandStates, (items) => items.at(-1)?.state === 'applied', 'finding applied')

    const resupplyTick = await nextTick()
    await setField(page.getByLabel('Status person'), '1', true)
    const released = await press(page.getByRole('button', { name: 'Queue release', exact: true }), '/command')
    assert.equal(JSON.parse(released.body).payload.observation.change, 'released')
    await eventually(commandStates, (items) => items.at(-1)?.text.includes('released person 1 at tick ' + resupplyTick),
      'release accepted')
    await ready()
    const account = Object.values((await state()).world.economy.accounts)
      .find((entry) => entry.owner.kind === 'organization' && entry.owner.id === 1).id
    const resupply = async (resource, amount, cause) => {
      await setField(page.getByLabel('Resupply account (ID)'), String(account))
      await setField(page.getByLabel('Resupply resource (ID)'), String(resource))
      await setField(page.getByLabel('Resupply amount (whole units)'), amount)
      await setField(page.getByLabel('Resupply cause'), cause)
      const count = (await commandStates()).length
      const sent = await press(page.getByRole('button', { name: 'Queue resupply', exact: true }), '/command')
      assert.deepEqual(JSON.parse(sent.body).payload,
        { kind: 'inject', account, resource, amount: Number(amount) * 1000, cause })
      await eventually(commandStates, (items) => items.length === count + 1, `${cause} accepted`)
      await ready()
    }
    await resupply(3, '5', 'host fuel resupply')
    await resupply(4, '10', 'host parts resupply')
    assert.ok((await commandStates()).slice(-3).every((item) => item.state === 'accepted'), 'all three await the step')
    await stepOne()
    await eventually(commandStates, (items) => items.every((item) => item.state === 'applied'), 'all commands applied')
    assert.ok(!(await commandStates()).some((item) => item.state === 'rejected'))

    // Recovery, read from the rendered panels.
    const restored = await read(institutions)
    assert.doesNotMatch(restored, /suspended, still titular/, 'the commander is restored')
    assert.equal(await institutions.locator('.chip[data-kind="detained"]').count(), 0, 'nobody is shown in custody')
    assert.match(restored, /innocent/)
    assert.match(restored, /guilt not established/)
    assert.doesNotMatch(restored, /guilt established/)
    const ended = institutions.locator('li[data-current="false"]', { hasText: 'ended' })
    assert.ok(await ended.count() >= 1, 'the deputy temporary service is ended and kept in history')
    assert.match(await read(ended.first()), /temporary: yes/i)
    assert.equal(await institutions.getByText('temporary service').count(), 0, 'no current acting cover remains')
    const economyText = await read(economy)
    for (const [cause, quantity] of [['host fuel resupply', '5.000'], ['host parts resupply', '10.000']]) {
      const rows = economy.locator('[data-ledger-row]', { hasText: cause })
      assert.equal(await rows.count(), 1, `exactly one visible ledger entry for ${cause}`)
      const row = await read(rows.first())
      assert.match(row, /Source/, 'a resupply is a source movement')
      assert.ok(row.includes(quantity), `${cause} shows ${quantity}: ${row}`)
    }

    assert.deepEqual(pageErrors, [])
    assert.equal(posts.filter((post) => post.url.endsWith('/command')).length, (await commandStates()).length)
    console.log(JSON.stringify({ status: 'PASS', scenario: fresh.scenario.id, commands_applied: (await commandStates()).length,
      final_tick: (await state()).tick, commander_restored: true, deputy_service_ended: true,
      resupply_ledger_rows_visible: await economy.locator('[data-ledger-row]', { hasText: 'resupply' }).count(), page_errors: pageErrors }))
  } catch (error) {
    if (page) {
      console.error(JSON.stringify({ browser_failure: String(error).slice(0, 600), page_errors: pageErrors,
        post_responses: responses.slice(-6), server_tick: await state().then((value) => `${value.tick} v${value.state_version}`).catch(() => 'unavailable'),
        submit_disabled: await page.getByRole('button', { name: 'Queue justice input', exact: true }).isDisabled().catch(() => 'n/a'),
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
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
