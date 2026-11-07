/**
 * PT-10 — UI inertness (doc 17): opening maps and interacting with zoom,
 * selection, filters and views must not produce an institutional command.
 *
 * The real server is left paused for the whole run, so any change to `tick`,
 * `state_version` or `state_hash` is a real defect rather than a running-state
 * race. Every request to `/api/` is recorded, and the check fails on any method
 * other than GET.
 *
 * Run: node scripts/map-inert-smoke.cjs
 */
const assert = require('node:assert/strict')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')
const { openTab } = require('./tab-nav.cjs')

const TABS = ['Overview', 'Map', 'People', 'Economy', 'Institutions', 'Events', 'Debug']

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
    try { last = await read(); if (predicate(last)) return last } catch { /* bounded wait */ }
    await delay(100)
  }
  throw new Error(`Timed out: ${description}; last=${JSON.stringify(last)}`)
}

/** Read-only geometry published by the map scene (see WORKER_REPORT.md). */
async function geometry(page) {
  const map = page.locator('.lab-map-canvas')
  await page.waitForFunction(() => document.querySelector('.lab-map-canvas')?.hasAttribute('data-map-geometry'))
  return JSON.parse(await map.getAttribute('data-map-geometry'))
}

/**
 * Convert a tile centre from the rendered world geometry to a client point.
 * Phaser fits a 640×480 canvas into the CSS box; `worldView` is the visible
 * world rectangle and `camera` its internal size, both read back from the page.
 */
async function clickWorld(page, worldX, worldY) {
  const geo = await geometry(page)
  const canvas = page.locator('canvas')
  await canvas.scrollIntoViewIfNeeded()
  const box = await canvas.boundingBox()
  assert.ok(box, 'map canvas must be rendered before a click')
  const gameX = (worldX - geo.worldView.x) * (geo.camera.width / geo.worldView.width)
  const gameY = (worldY - geo.worldView.y) * (geo.camera.height / geo.worldView.height)
  const clientX = box.x + gameX * (box.width / geo.game.width)
  const clientY = box.y + gameY * (box.height / geo.game.height)
  assert.ok(gameX >= 0 && gameX <= geo.camera.width && gameY >= 0 && gameY <= geo.camera.height,
    `tile must be inside the camera viewport; game point ${gameX},${gameY}`)
  await page.mouse.click(clientX, clientY)
  return geo
}

const SETUP_TICKS = 12

async function main() {
  const root = path.resolve(__dirname, '../../..')
  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'),
    ['--port', String(port), '--seed', '42', '--population', '8',
      '--static-root', path.resolve(__dirname, '../dist')],
    { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  let stderr = ''
  server.stderr.setEncoding('utf8')
  server.stderr.on('data', (data) => { stderr += data })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => (await fetch(`${origin}/api/v1/simulation/state`)).json()

  let browser
  let page
  const apiRequests = []
  const actions = []
  try {
    // Setup, outside the recorded window: advance the paused laboratory so the
    // event timeline, filters and why view act on recorded events, not an empty list.
    const initial = await eventually(state, (value) => value.tick === 0, 'listener startup')
    const stepped = await fetch(`${origin}/api/v1/simulation/step`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-FDE-Lab': '1' },
      body: JSON.stringify({ schema_version: 1, request_id: 'pt10-setup-step',
        expected_instance_id: initial.instance_id, expected_state_version: initial.state_version, ticks: SETUP_TICKS }),
    })
    assert.equal(stepped.status, 200, `setup step must be accepted: ${await stepped.text()}`)
    const before = await eventually(state, (value) => value.tick === SETUP_TICKS && value.running === false, 'setup ticks')
    assert.equal(before.running, false, 'PT-10 keeps the simulation paused for the whole run')
    assert.ok(Array.isArray(before.events) && before.events.length > 0, 'the setup ticks must record events to filter')
    const spawn = before.scenario.map.spawns.find((entry) =>
      before.world.movement.positions[String(entry.person)]?.known_at === entry.region)
    assert.ok(spawn, 'the snapshot must record at least one confirmed regional position to click')
    const personName = before.world.people[String(spawn.person)]?.name ?? `Person ${spawn.person}`

    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
    const pageErrors = []
    page.on('pageerror', (error) => pageErrors.push(String(error)))
    page.on('request', (request) => {
      if (!request.url().includes('/api/')) return
      const url = new URL(request.url())
      apiRequests.push({ method: request.method(), path: url.pathname, query: url.search })
    })

    await page.goto(`${origin}/?mode=live`)
    await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
    actions.push('load the live shell')

    await openTab(page, 'Map')
    await page.waitForSelector('canvas', { timeout: 15000 })
    await geometry(page)
    actions.push('open the Map tab')

    // World view ↔ quadrant and a region change, as a visitor would.
    await page.getByRole('button', { name: 'World map', exact: true }).click()
    await eventually(() => geometry(page), (geo) => geo.mode === 'world', 'world view')
    actions.push('switch to world view')
    await page.getByRole('button', { name: 'Quadrant', exact: true }).click()
    await eventually(() => geometry(page), (geo) => geo.mode === 'quadrant', 'quadrant view')
    actions.push('switch to the quadrant view')
    await page.getByLabel('Map region').fill('2')
    await eventually(() => geometry(page), (geo) => geo.mode === 'quadrant' && geo.region === 2, 'region 2')
    actions.push('change the map region to 2')
    await page.getByLabel('Map region').fill(String(spawn.region))
    await eventually(() => geometry(page), (geo) => geo.mode === 'quadrant' && geo.region === spawn.region, 'spawn region')
    actions.push(`change the map region to ${spawn.region}`)

    // D5a: the quadrant reads its local grid on demand and paints per-tile
    // terrain. The read is a GET, the painted grid mixes terrains, and the
    // uniform fallback is gone only after a validated answer arrives.
    const localView = await eventually(() => geometry(page),
      (geo) => geo.mode === 'quadrant' && geo.local?.status === 'loaded' &&
        geo.local.distinct_terrains > 1,
      'local terrain painted')
    const localReads = apiRequests.filter((request) =>
      /^\/api\/v1\/lab\/regions\/\d+\/local$/.test(request.path))
    assert.ok(localReads.length > 0, 'the quadrant read its local terrain')
    assert.ok(localReads.every((request) => request.method === 'GET'),
      'the local terrain read must be a GET')
    actions.push(`read and paint local terrain for region ${localView.local.region} ` +
      `(${localView.local.distinct_terrains} terrains, ${localView.local.crossings} crossings)`)

    // D5b: the quadrant also reads derived positions with GET only. The ring
    // retains ticks 1..SETUP_TICKS; a cursor at tick 0 is an explicit
    // not-retained answer, never an invented marker.
    const positionsView = await eventually(() => geometry(page),
      (geo) => geo.mode === 'quadrant' && geo.positions?.status === 'loaded' &&
        geo.positions.tick === SETUP_TICKS,
      'derived local positions loaded')
    const positionReads = apiRequests.filter((request) =>
      /^\/api\/v1\/lab\/regions\/\d+\/positions$/.test(request.path))
    assert.ok(positionReads.length > 0, 'the quadrant read its local positions')
    assert.ok(positionReads.every((request) => request.method === 'GET'),
      'the local positions read must be a GET')
    actions.push(`read derived local positions for region ${positionsView.region} at tick ` +
      `${positionsView.positions.tick}`)

    await page.evaluate(() => { window.location.hash = '#tab=map&tick=0' })
    const outside = await eventually(() => geometry(page),
      (geo) => geo.positions?.status === 'loaded' && geo.positions.tick === 0 &&
        geo.positions.people === null,
      'tick 0 outside the positions ring')
    assert.equal(outside.positions.requested_tick, 0)
    assert.equal(await page.locator('[data-local-positions-status]').innerText(),
      'local positions not retained for tick 0')
    actions.push('read a cursor tick outside the retained positions ring')
    await page.evaluate(() => { window.location.hash = '#tab=map' })
    await eventually(() => geometry(page),
      (geo) => geo.positions?.status === 'loaded' && geo.positions.tick === SETUP_TICKS,
      'live positions restored')

    // Wheel zoom in and out over the canvas.
    const canvas = page.locator('canvas')
    await canvas.scrollIntoViewIfNeeded()
    const box = await canvas.boundingBox()
    assert.ok(box, 'map canvas must be visible for wheel zoom')
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    const zoomBefore = await geometry(page)
    await page.mouse.wheel(0, -300)
    await eventually(() => geometry(page), (geo) => geo.worldView.width !== zoomBefore.worldView.width, 'wheel zoom in')
    actions.push('wheel zoom in over the canvas')
    const zoomed = await geometry(page)
    await page.mouse.wheel(0, 300)
    await eventually(() => geometry(page), (geo) => geo.worldView.width !== zoomed.worldView.width, 'wheel zoom out')
    actions.push('wheel zoom out over the canvas')

    // Round 5: pan is presentation-only. Zoom in first so the world is larger
    // than the viewport on both axes, then drag: the camera moves, the hash does not.
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    for (let step = 0; step < 5; step += 1) await page.mouse.wheel(0, -300)
    await eventually(() => geometry(page),
      (geo) => geo.worldView.width < zoomed.worldView.width * 0.9, 'wheel zoom in for pan')
    const hashBeforePan = await page.evaluate(() => location.hash)
    const beforeDrag = await geometry(page)
    await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
    await page.mouse.down()
    await page.mouse.move(box.x + box.width / 2 + 90, box.y + box.height / 2 + 60, { steps: 8 })
    await page.mouse.up()
    const afterDrag = await eventually(() => geometry(page),
      (geo) => geo.worldView.x !== beforeDrag.worldView.x || geo.worldView.y !== beforeDrag.worldView.y,
      'drag pan')
    assert.equal(await page.evaluate(() => location.hash), hashBeforePan,
      'a drag pan must not change the URL hash')
    assert.equal(await page.evaluate(() => /person=|tile=/.test(location.hash)), false,
      'a drag that moves more than a few pixels is a pan, never a selection')
    actions.push('drag the canvas to pan the camera')

    // Arrow keys pan while the map region has focus, and still send nothing.
    const canvasRegion = page.locator('.lab-map-canvas')
    await canvasRegion.focus()
    assert.equal(await page.evaluate(() => document.activeElement?.classList.contains('lab-map-canvas')), true,
      'the focusable map region must own keyboard focus')
    await page.keyboard.press('ArrowRight')
    const afterArrow = await eventually(() => geometry(page),
      (geo) => geo.worldView.x !== afterDrag.worldView.x, 'arrow pan')
    assert.equal(await page.evaluate(() => location.hash), hashBeforePan,
      'arrow pan must not change the URL hash')
    assert.notEqual(afterArrow.worldView.x, afterDrag.worldView.x)
    const mapWorldSize = before.scenario.map.quadrant_size * 16
    for (const [gesture, geo] of [['drag', afterDrag], ['arrow', afterArrow]]) {
      assert.ok(geo.worldView.x >= -1 && geo.worldView.x + geo.worldView.width <= mapWorldSize + 1,
        `pan must stay inside the map bounds (${gesture})`)
    }
    actions.push('pan with ArrowRight while the map has focus')

    // Recentre resets zoom and scroll to the fitted view.
    await page.getByRole('button', { name: 'Recentre', exact: true }).click()
    const expectedZoom = Math.min(640 / (before.scenario.map.quadrant_size * 16),
      480 / (before.scenario.map.quadrant_size * 16)) * 0.94
    const recentred = await eventually(() => geometry(page),
      (geo) => Math.abs(geo.zoom - expectedZoom) < 0.002, 'recentre resets the camera')
    assert.ok(Math.abs(recentred.zoom - expectedZoom) < 0.002, 'Recentre restores the fitted zoom')
    assert.equal(await page.evaluate(() => location.hash), hashBeforePan,
      'Recentre must not change the URL hash')
    actions.push('recentre the camera')

    // Keyboard tile focus: the visible mode button turns arrows into cursor
    // movement. Enter selects the focused tile exactly as a click does.
    await canvasRegion.focus()
    const arrowMode = page.getByRole('button', { name: 'Arrow keys: pan', exact: true })
    await arrowMode.click()
    assert.equal(await page.locator('button[aria-pressed="true"]', { hasText: 'Arrow keys' }).count(), 1,
      'the arrow mode is a visible pressed toggle')
    await canvasRegion.focus()
    const focusStatus = page.locator('[data-map-focus-status]')
    const keyboardPersonInspector = page.getByRole('region', { name: 'Person inspector' })
    await page.keyboard.press('Shift+ArrowRight')
    const firstFocus = await eventually(async () => focusStatus.innerText(),
      (text) => text.startsWith('Tile focus:'), 'tile focus announcement')
    assert.match(firstFocus, /^Tile focus: region \d+, x \d+, y \d+\./,
      'Shift+Arrow moves the tile focus cursor from its starting centre')
    await page.keyboard.press('ArrowDown')
    await eventually(async () => focusStatus.innerText(),
      (text) => text.startsWith('Tile focus:') && text !== firstFocus, 'second tile focus move')
    const hashBeforeKeyboard = await page.evaluate(() => location.hash)
    await page.keyboard.press('Enter')
    const keyboardTileHash = await eventually(() => page.evaluate(() => location.hash),
      (hash) => hash !== hashBeforeKeyboard && /(?:^|[#&])tile=/.test(hash), 'Enter selects the focused tile')
    assert.match(await page.getByRole('region', { name: 'Tile inspector' }).innerText(),
      /region \d+ · x \d+, y \d+/, 'the inspector opens the keyboard-selected tile')
    actions.push(`focus a tile with the arrow keys and press Enter (${keyboardTileHash})`)

    // n and p move through the region's markers in ID order; Enter selects.
    await page.keyboard.press('n')
    const markerFocus = await eventually(async () => focusStatus.innerText(),
      (text) => text.startsWith('Person focus: #'), 'person marker announcement')
    const firstMarker = Number(/^Person focus: #(\d+)/.exec(markerFocus)?.[1])
    assert.ok(Number.isSafeInteger(firstMarker) && firstMarker >= 1, 'the announcement names the marker id')
    await page.keyboard.press('Enter')
    await eventually(() => page.evaluate(() => location.hash),
      (hash) => hash.includes(`person=${firstMarker}`), 'Enter selects the focused marker')
    await keyboardPersonInspector.waitFor({ state: 'visible', timeout: 5000 })
    assert.match(await keyboardPersonInspector.innerText(), new RegExp(`#${firstMarker}\\b`),
      'the person inspector opens the keyboard-selected marker')
    actions.push(`press n to focus person ${firstMarker} and Enter to select`)

    await page.keyboard.press('p')
    const previousFocus = await eventually(async () => focusStatus.innerText(),
      (text) => text.startsWith('Person focus: #'), 'previous marker announcement')
    const previousMarker = Number(/^Person focus: #(\d+)/.exec(previousFocus)?.[1])
    assert.ok(Number.isSafeInteger(previousMarker) && previousMarker >= 1, 'p names the previous marker id')
    await page.keyboard.press('Enter')
    await eventually(() => page.evaluate(() => location.hash),
      (hash) => hash.includes(`person=${previousMarker}`), 'Enter selects the previous marker')
    actions.push(`press p to focus person ${previousMarker} and Enter to select`)

    // Escape clears the focus cursor first, the selection second, as before.
    await page.keyboard.press('Escape')
    await eventually(async () => focusStatus.innerText(),
      (text) => text.includes('Focus cursor cleared'), 'first Escape clears the focus cursor')
    assert.equal(await page.evaluate(() => location.hash).then((hash) => hash.includes(`person=${previousMarker}`)), true,
      'the selection survives the first Escape')
    assert.equal(await keyboardPersonInspector.isVisible(), true)
    await page.keyboard.press('Escape')
    await eventually(() => page.evaluate(() => location.hash), (hash) => !hash.includes('person='),
      'second Escape clears the selection')
    assert.equal(await keyboardPersonInspector.isVisible(), false)
    actions.push('press Escape twice: focus cursor first, then the selection')

    // Click a person marker at its derived local tile (the spawn fallback is
    // used only when the server records no positions).
    const markerView = await geometry(page)
    const spawnMarker = markerView.positions?.people?.find((person) => person.person === spawn.person)
    assert.ok(spawnMarker, 'the clicked person has a derived local marker')
    await clickWorld(page, spawnMarker.x * 16 + 8, spawnMarker.y * 16 + 8)
    await eventually(() => page.evaluate(() => location.hash), (hash) => hash.includes(`person=${spawn.person}`), 'person selected')
    const personInspector = page.getByRole('region', { name: 'Person inspector' })
    await personInspector.waitFor({ state: 'visible', timeout: 5000 })
    assert.match(await personInspector.innerText(), new RegExp(`#${spawn.person}\\b`),
      'the inspector shows the clicked person')
    actions.push(`click person ${spawn.person} (${personName}) on the map`)

    // Escape closes the selection/inspector.
    await page.keyboard.press('Escape')
    await eventually(() => page.evaluate(() => location.hash), (hash) => !hash.includes('person='), 'Escape clears the person')
    assert.equal(await personInspector.isVisible(), false)
    actions.push('press Escape to close the person inspector')

    // Click a tile, then inspect its recorded facts.
    const tileX = (spawn.x + 10) % 32
    const tileY = (spawn.y + 10) % 32
    await clickWorld(page, tileX * 16 + 8, tileY * 16 + 8)
    await eventually(() => page.evaluate(() => location.hash),
      (hash) => hash.includes(`tile=${spawn.region}.${tileX}.${tileY}`), 'tile selected')
    const tileInspector = page.getByRole('region', { name: 'Tile inspector' })
    await tileInspector.waitFor({ state: 'visible', timeout: 5000 })
    assert.match(await tileInspector.innerText(), new RegExp(`region ${spawn.region} · x ${tileX}, y ${tileY}`),
      'the inspector shows the clicked tile coordinates')
    actions.push(`click tile ${spawn.region}.${tileX}.${tileY} on the map`)

    // The non-pointer person selector changes the person and the map keeps up.
    const second = Object.keys(before.world.people).map(Number).find((id) => id !== spawn.person)
    const secondRegion = before.world.movement.positions[String(second)]?.known_at
    assert.ok(Number.isSafeInteger(secondRegion), 'the second person must have a confirmed region for focus')
    await page.getByLabel('Inspect person').selectOption(String(second))
    await eventually(() => page.evaluate(() => location.hash),
      (hash) => hash.includes(`person=${second}`) && !hash.includes('tile='), 'selector changes the person')
    await eventually(() => geometry(page),
      (geo) => geo.mode === 'quadrant' && geo.region === secondRegion, 'selector focuses the recorded region')
    await personInspector.waitFor({ state: 'visible', timeout: 5000 })
    actions.push(`change the person to ${second} through the inspector selector and focus region ${secondRegion}`)
    await page.getByLabel('Inspect person').selectOption('')
    await eventually(() => page.evaluate(() => location.hash), (hash) => !hash.includes('person='), 'selector clears the person')
    actions.push('clear the person through the inspector selector')

    // Round-1 filters and views: People sorting.
    await openTab(page, 'People')
    await page.locator('button.people__sort[data-column="satiety"]').click()
    assert.equal(await page.locator('th[aria-sort="descending"] button[data-column="satiety"]').count(), 1,
      'People sorting is presentation-only and responsive')
    actions.push('sort the People table by satiety')

    // Event timeline filters and the why view, on the events the setup ticks recorded.
    await openTab(page, 'Events')
    const timelineRows = await page.locator('.timeline__row').count()
    await page.getByLabel('Tick from').fill('0')
    await page.getByLabel('Tick from').press('Tab')
    await page.getByLabel('Tick to').fill('5')
    await page.getByLabel('Tick to').press('Tab')
    const clear = page.getByRole('button', { name: 'Clear filters' })
    await eventually(async () => clear.isEnabled(), Boolean, 'event filters accepted')
    await clear.click()
    actions.push(`apply and clear the event timeline tick filters (timeline rows: ${timelineRows})`)
    await page.getByRole('heading', { name: 'Why', exact: true }).waitFor({ state: 'visible' })
    assert.ok(timelineRows > 0, 'PT-10 exercises the why view on a recorded event')
    {
      await page.locator('.timeline__row').first().click()
      await page.getByRole('heading', { name: 'What happened', exact: true }).waitFor({ state: 'visible' })
      actions.push('open the why view for the first recorded event')
    }

    // Cursor actions are presentation-only too: `[` / `]` and the "Select tick"
    // control change only the URL hash and must not reach /api/.
    await openTab(page, 'Overview')
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.keyboard.press(']')
    await eventually(() => page.evaluate(() => location.hash), (hash) => hash.includes('tick='), '] sets the cursor')
    const firstCursorHash = await page.evaluate(() => location.hash)
    await page.keyboard.press('[')
    await eventually(() => page.evaluate(() => location.hash), (hash) => hash !== firstCursorHash, '[ moves to the previous tick')
    await page.getByRole('button', { name: /^Select tick/ }).click()
    actions.push('move the tick cursor with [ and ] and click Select tick')

    // D1: reading older history is a GET. "Load older events" must reach the
    // retained log and render real records without a mutation request.
    await openTab(page, 'Events')
    const loadOlder = page.locator('button[data-history="older"]')
    await loadOlder.waitFor({ state: 'visible' })
    assert.equal(await loadOlder.isEnabled(), true, 'the shell wires the read-only history pager')
    await loadOlder.click()
    const olderNote = await eventually(async () => page.locator('.older__note').innerText(),
      (text) => /older records? loaded|retains no older record/.test(text), 'older events read')
    assert.match(olderNote, /older records? loaded|retains no older record/)
    actions.push(`load older events from the retained log (${olderNote.trim()})`)

    // D1: a cursor older than the snapshot window reads that tick's real records
    // instead of repeating the round-5 "older than the returned window" notice.
    // The row label is "t<tick>", followed by " · Day D · HH:00" when a calendar is recorded.
    const oldestLoadedTick = Number(/^t(\d+)/.exec((await page.locator('.timeline__tick').first().innerText()).trim())?.[1])
    assert.ok(Number.isSafeInteger(oldestLoadedTick), 'the older page names a recorded tick')
    await page.evaluate((tick) => { window.location.hash = `#tab=events&tick=${tick}` }, oldestLoadedTick)
    const historyCount = page.locator('#panel-events .cursor-count')
    const countText = await eventually(async () => historyCount.innerText(),
      (text) => !/older than the returned event window/.test(text) && /record/.test(text),
      'the older tick is answered with real records')
    assert.match(countText, new RegExp(`tick ${oldestLoadedTick}`), 'the count names the cursor tick')
    assert.doesNotMatch(countText, /older than the returned event window/)
    actions.push(`set the cursor to tick ${oldestLoadedTick} and read its records`)

    // D1: the person inspector lists that person's recorded history (actor=).
    await openTab(page, 'Map')
    const historyPerson = Number(before.events.find((event) => typeof event.actor === 'number')?.actor)
    assert.ok(Number.isSafeInteger(historyPerson) && historyPerson >= 1,
      'the setup ticks record an actor-bearing event')
    await page.getByLabel('Inspect person').selectOption(String(historyPerson))
    await eventually(() => page.evaluate(() => location.hash),
      (hash) => hash.includes(`person=${historyPerson}`), 'history person selected')
    const inspectorHistory = page.locator('section[aria-labelledby="inspector-history-heading"]')
    await inspectorHistory.waitFor({ state: 'visible', timeout: 10000 })
    await eventually(async () => inspectorHistory.innerText(),
      (text) => /recorded event/.test(text) && !/could not be read|Reading this person/.test(text),
      'person history read')
    assert.match(await inspectorHistory.innerText(), /recorded events? name this person/)
    actions.push(`read the recorded history of person ${historyPerson} in the inspector`)

    // Leave the shell exactly as the pre-D1 steps left it: no person, no cursor.
    await page.keyboard.press('Escape')
    await eventually(() => page.evaluate(() => location.hash), (hash) => !hash.includes('person='),
      'Escape clears the history person')
    await page.evaluate(() => { window.location.hash = '#tab=events' })
    await eventually(() => page.evaluate(() => location.hash), (hash) => !hash.includes('tick='),
      'the cursor is cleared after reading older history')


    // Every documented tab, one click each.
    for (const tab of TABS) {
      await openTab(page, tab)
    }
    actions.push(`switch through all ${TABS.length} tabs`)

    // A reload of the hash reopens the same selection (A5 round trip).
    await page.goto(`${origin}/?mode=live#tab=map&tile=${spawn.region}.${tileX}.${tileY}`)
    await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
    await page.getByRole('region', { name: 'Tile inspector' }).waitFor({ state: 'visible', timeout: 15000 })
    assert.match(await page.getByRole('region', { name: 'Tile inspector' }).innerText(),
      new RegExp(`region ${spawn.region} · x ${tileX}, y ${tileY}`), 'a reload of the hash reopens the tile')
    actions.push(`reload a deep link to tile ${spawn.region}.${tileX}.${tileY}`)

    // Assertions from the plan.
    const nonGet = apiRequests.filter((request) => request.method !== 'GET')
    assert.deepEqual(nonGet, [], 'PT-10: no request other than GET may reach /api/')
    const history = apiRequests.filter((request) => request.path === '/api/v1/events')
    assert.ok(history.some((request) => request.query.includes('before=')), 'older pages use the before cursor')
    assert.ok(history.some((request) => request.query.includes('from_tick=') && request.query.includes('to_tick=')),
      'the cursor tick is read by tick range')
    assert.ok(history.some((request) => request.query.includes('actor=')), 'the person history is read by actor')
    const after = await state()
    assert.equal(after.running, false, 'the simulation stayed paused throughout')
    assert.equal(after.tick, before.tick, 'PT-10: tick is unchanged')
    assert.equal(after.state_version, before.state_version, 'PT-10: state_version is unchanged')
    assert.equal(after.state_hash, before.state_hash, 'PT-10: state_hash is unchanged')
    assert.deepEqual(pageErrors, [], 'PT-10: the page logged no errors')

    console.log(JSON.stringify({
      status: 'PASS',
      check: 'PT-10 UI inertness',
      invariant: 'map, zoom, filters and views produce no institutional command',
      paused_throughout: true,
      before: { tick: before.tick, state_version: before.state_version, state_hash: before.state_hash },
      after: { tick: after.tick, state_version: after.state_version, state_hash: after.state_hash },
      hash: await page.evaluate(() => location.hash),
      api_requests: apiRequests,
      non_get_api_requests: nonGet.length,
      position_reads: apiRequests.filter((request) =>
        /^\/api\/v1\/lab\/regions\/\d+\/positions$/.test(request.path)).length,
      position_reads_get_only: true,
      history_requests: apiRequests.filter((request) => request.path === '/api/v1/events').length,
      history_cursor_read: countText.trim(),
      pan_supported: true,
      keyboard_map_focus: true,
      actions,
      page_errors: pageErrors,
    }))
  } catch (error) {
    console.error(JSON.stringify({ status: 'FAIL', check: 'PT-10 UI inertness',
      browser_failure: String(error), api_requests: apiRequests, actions }))
    throw error
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (stderr && process.env.FDE_VERBOSE) process.stderr.write(stderr)
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
