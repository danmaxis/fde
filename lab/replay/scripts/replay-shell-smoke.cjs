/**
 * Replay-shell smoke: the built `dist` is served by a tiny static Node server,
 * with no `fde-server` and no simulation API. It proves the replay viewer is a
 * self-contained, read-only tab shell:
 *
 *   - every recorded-data tab renders (Overview, Accounts, Inspector, Scheduled
 *     work, Evidence, Map);
 *   - the Map tab says no map is recorded, because the shipped export has none;
 *   - the active tab and frame round-trip through the URL hash;
 *   - the sticky timeline moves frames (and its tick readout follows);
 *   - no request other than GET is made, and only static assets are fetched;
 *   - there is no horizontal page scroll at 390 px;
 *   - the console logs no errors.
 *
 * Screenshots of every tab are written at 1440×900 and 390×844 in both colour
 * schemes (`colorScheme: 'dark' | 'light'`).
 *
 * Run: node scripts/replay-shell-smoke.cjs
 * Env: FDE_CHROMIUM_EXECUTABLE (optional Playwright Chromium path)
 */
const assert = require('node:assert/strict')
const fs = require('node:fs')
const http = require('node:http')
const path = require('node:path')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

const TABS = [
  { digit: '1', label: 'Overview', slug: 'overview' },
  { digit: '2', label: 'Accounts', slug: 'accounts' },
  { digit: '3', label: 'Inspector', slug: 'inspector' },
  { digit: '4', label: 'Scheduled work', slug: 'scheduled-work' },
  { digit: '5', label: 'Evidence', slug: 'evidence' },
  { digit: '6', label: 'Map', slug: 'map' },
]
const VIEWPORTS = [
  { name: '1440x900', width: 1440, height: 900 },
  { name: '390x844', width: 390, height: 844 },
]
const SCHEMES = ['dark', 'light']
const OUT = '/tmp/opencode/data-calendar-shots'
const DIST = path.resolve(__dirname, '../dist')

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.png': 'image/png',
  '.svg': 'image/svg+xml',
  '.ico': 'image/x-icon',
}

/** Static file server for the built viewer. Records every request it sees. */
function createStaticServer(requests) {
  const server = http.createServer((request, response) => {
    const url = new URL(request.url ?? '/', 'http://127.0.0.1')
    const pathname = decodeURIComponent(url.pathname)
    requests.push({ method: request.method, path: pathname })

    if (request.method !== 'GET' && request.method !== 'HEAD') {
      response.writeHead(405, { Allow: 'GET, HEAD', 'Content-Length': '0' })
      response.end()
      return
    }

    const relative = pathname === '/' ? 'index.html' : pathname.replace(/^\/+/, '')
    const target = path.resolve(DIST, relative)
    if (!target.startsWith(`${DIST}${path.sep}`) || !fs.existsSync(target) || !fs.statSync(target).isFile()) {
      response.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' })
      response.end('not found')
      return
    }
    const body = fs.readFileSync(target)
    response.writeHead(200, {
      'Content-Type': MIME[path.extname(target)] ?? 'application/octet-stream',
      'Content-Length': body.length,
      'Cache-Control': 'no-store',
    })
    if (request.method === 'HEAD') response.end()
    else response.end(body)
  })
  return server
}

function listen(server) {
  return new Promise((resolve, reject) => {
    server.once('error', reject)
    server.listen(0, '127.0.0.1', () => resolve(server.address().port))
  })
}

async function waitForShell(page) {
  await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null, { timeout: 20000 })
  await page.waitForFunction(() => document.querySelector('[data-role=frame]') !== null, { timeout: 20000 })
}

/** Read-only geometry published by the map canvas for the smoke to assert. */
async function labGeometry(page) {
  const canvas = page.locator('.lab-map-canvas')
  await page.waitForFunction(() =>
    document.querySelector('.lab-map-canvas')?.hasAttribute('data-map-geometry'))
  return JSON.parse(await canvas.getAttribute('data-map-geometry'))
}

async function main() {
  if (!fs.existsSync(path.join(DIST, 'index.html'))) throw new Error('run `npm run build` before the replay smoke')
  if (!fs.existsSync(path.join(DIST, 'replay.json'))) throw new Error('dist/replay.json is missing; the viewer would report a load error')
  const replay = JSON.parse(fs.readFileSync(path.join(DIST, 'replay.json'), 'utf8'))
  assert.ok(Array.isArray(replay.frames) && replay.frames.length > 8, 'the exported replay must carry enough frames to move through')
  assert.equal(replay.map, undefined, 'the shipped replay.json records no map; the Map tab must say so')
  fs.mkdirSync(OUT, { recursive: true })

  const requests = []
  const server = createStaticServer(requests)
  const port = await listen(server)
  const origin = `http://127.0.0.1:${port}`
  const screenshots = []
  let labReplaySummary = null
  let browser
  try {
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })

    // ---- Functional contract, one desktop page ---------------------------
    const page = await browser.newPage({
      viewport: { width: 1440, height: 900 }, colorScheme: 'dark',
    })
    const pageErrors = []
    const consoleErrors = []
    page.on('pageerror', (error) => pageErrors.push(String(error)))
    page.on('console', (message) => { if (message.type() === 'error') consoleErrors.push(message.text()) })

    await page.goto(`${origin}/#tab=overview&frame=1`)
    await waitForShell(page)

    for (const entry of TABS) {
      await page.getByRole('tab', { name: entry.label, exact: true }).click()
      await page.locator(`#panel-${entry.slug}`).waitFor({ state: 'visible', timeout: 15000 })
      assert.equal(
        await page.getByRole('tab', { name: entry.label, exact: true }).getAttribute('aria-selected'),
        'true',
        `${entry.label} announces itself as the active tab`,
      )
      assert.equal(await page.locator(`#panel-${entry.slug}-heading`).isVisible(), true,
        `${entry.label} renders its heading`)
      assert.equal(await page.evaluate(() => location.hash), `#tab=${entry.slug}&frame=1`,
        `${entry.label} writes the tab and frame into the hash`)
    }

    // The shipped export has no laboratory map, so the Map tab states the
    // absence and draws no canvas instead of an empty quadrant.
    assert.equal((await page.locator('[data-replay-map-status]').innerText()).trim(),
      'no map recorded in this replay',
      'the Map tab says no map is recorded')
    assert.equal(await page.locator('.lab-map-canvas').count(), 0,
      'the Map tab draws no canvas without a recorded map')

    // The 1–6 shortcuts switch the replay tabs (and 7 stays live-only).
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.keyboard.press('2')
    await page.waitForFunction(() => location.hash === '#tab=accounts&frame=1')
    assert.equal(await page.locator('#panel-accounts').isVisible(), true, 'digit 2 opens Accounts')
    const beforeIgnored = await page.evaluate(() => location.hash)
    await page.keyboard.press('7')
    await delay(120)
    assert.equal(await page.evaluate(() => location.hash), beforeIgnored, 'digit 7 is not a replay tab')
    await page.keyboard.press('6')
    await page.waitForFunction(() => location.hash === '#tab=map&frame=1')
    assert.equal(await page.locator('#panel-map').isVisible(), true, 'digit 6 opens Map')
    await page.keyboard.press('5')
    await page.waitForFunction(() => location.hash === '#tab=evidence&frame=1')

    // A deep link restores the tab and the exact frame position.
    const deepFrame = 7
    await page.goto(`${origin}/#tab=inspector&frame=${deepFrame}`)
    await waitForShell(page)
    await page.locator('#panel-inspector').waitFor({ state: 'visible', timeout: 15000 })
    assert.equal(await page.getByRole('tab', { name: 'Inspector', exact: true }).getAttribute('aria-selected'), 'true',
      'a deep link opens its tab')
    assert.equal(await page.locator('[data-role=frame]').innerText(), String(deepFrame), 'a deep link restores the frame')
    assert.equal(await page.locator('[data-role=tick]').innerText(), String(replay.frames[deepFrame - 1].tick),
      'the tick readout is the recorded tick of that frame')

    // The bar itself names the playback keys, not only the tab hint.
    const barKeys = await page.locator('.topbar__keys').innerText()
    for (const key of ['Space', 'period', 'comma', 'brackets']) {
      assert.ok(barKeys.includes(key), `the replay top bar names ${key}: ${barKeys}`)
    }
    assert.ok(barKeys.includes('cursor'), 'the replay top bar names the frame tick as the cursor')

    // A replay document records ticks only: the bar says the calendar is not
    // recorded instead of assuming a 24-hour day.
    assert.equal((await page.locator('[data-role=calendar]').innerText()).trim(), 'calendar not recorded',
      'the replay top bar says the calendar is not recorded')
    const replayBar = await page.locator('header.topbar').innerText()
    assert.ok(!replayBar.includes('Day '), `the replay top bar never invents a day: ${replayBar}`)

    // The sticky timeline moves frames, and Previous moves back.
    await page.getByRole('button', { name: 'Next', exact: true }).click()
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), deepFrame + 1)
    assert.equal(await page.locator('[data-role=frame]').innerText(), String(deepFrame + 1), 'Next advances one frame')
    assert.equal(await page.locator('[data-role=tick]').innerText(), String(replay.frames[deepFrame].tick),
      'the tick readout follows the new frame')
    await page.getByRole('button', { name: 'Previous', exact: true }).click()
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), deepFrame)
    assert.equal(await page.locator('[data-role=frame]').innerText(), String(deepFrame), 'Previous moves back one frame')

    // ---- Playback shortcuts: space, period, comma and the brackets ---------
    // Every one of them moves recorded frames only: no request, no tick
    // invented, and the hash keeps `frame` and the tab.
    const ticks = replay.frames.map((frame) => frame.tick)
    assert.ok(new Set(ticks).size > 1, 'the export repeats ticks, so the bracket step is meaningful')
    // Mirror the model's rule exactly: the previous frame with a different tick,
    // or the current frame when no other tick is reachable.
    const expectedPrevious = (index) => {
      for (let previous = index - 1; previous >= 0; previous -= 1) {
        if (ticks[previous] !== ticks[index]) return previous
      }
      return index
    }
    const replayFetches = () => requests.filter((request) => request.path === '/replay.json').length
    const fetchedBefore = replayFetches()
    const frameNow = async () => Number(await page.locator('[data-role=frame]').innerText())
    const tickNow = async () => Number(await page.locator('[data-role=tick]').innerText())
    const cursorNow = async () => (await page.locator('[data-role=cursor]').innerText()).trim()

    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.keyboard.press('.')
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), deepFrame + 1)
    assert.equal(await frameNow(), deepFrame + 1, 'period advances exactly one frame')
    assert.equal(await tickNow(), replay.frames[deepFrame].tick, 'the tick readout follows the frame')
    assert.equal(await cursorNow(), `Cursor: tick ${replay.frames[deepFrame].tick}`,
      'the selected frame tick is the replay cursor')

    await page.keyboard.press(',')
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), deepFrame)
    assert.equal(await frameNow(), deepFrame, 'comma steps back exactly one frame')

    // Space starts recorded playback; the frame advances on its own timer.
    await page.keyboard.press(' ')
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), deepFrame + 1, { timeout: 10000 })
    assert.equal(await page.getByRole('button', { name: 'Pause replay', exact: true })
      .getAttribute('aria-pressed'), 'true', 'space starts recorded playback')
    await page.keyboard.press(' ')
    await page.getByRole('button', { name: 'Replay', exact: true }).waitFor({ timeout: 5000 })
    const pausedFrame = await frameNow()
    assert.equal(await page.getByRole('button', { name: 'Replay', exact: true })
      .getAttribute('aria-pressed'), 'false', 'space pauses recorded playback')
    await delay(1500)
    assert.equal(await frameNow(), pausedFrame, 'a paused replay does not advance by itself')

    // Brackets move to frames whose ticks differ, never a bare frame step. Start
    // at the first recorded frame: the export repeats tick 0 there, so a plain
    // one-frame move could not satisfy this by accident.
    const moveSlider = async (value) => {
      await page.locator('input[type=range]').evaluate((element, next) => {
        element.value = String(next)
        element.dispatchEvent(new Event('input', { bubbles: true }))
        element.dispatchEvent(new Event('change', { bubbles: true }))
      }, value)
    }
    await moveSlider(0)
    await page.waitForFunction(() => location.hash.endsWith('&frame=1'))
    assert.equal(await tickNow(), ticks[0], 'the first frame carries its recorded tick')
    const firstDifferentTick = ticks.findIndex((tick) => tick !== ticks[0])
    assert.ok(firstDifferentTick > 1, 'the first frames repeat a tick, so the bracket step must skip them')
    await page.keyboard.press(']')
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), firstDifferentTick + 1)
    assert.equal(await frameNow(), firstDifferentTick + 1, '] skips every frame that repeats the current tick')
    assert.equal(await tickNow(), ticks[firstDifferentTick], 'the bracket step lands on a different tick')
    assert.equal(await cursorNow(), `Cursor: tick ${ticks[firstDifferentTick]}`,
      'the replay cursor follows the bracket step')
    const backTarget = expectedPrevious(firstDifferentTick)
    assert.notEqual(backTarget, firstDifferentTick, 'an earlier frame records a different tick to step back to')
    await page.keyboard.press('[')
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), backTarget + 1)
    assert.equal(await frameNow(), backTarget + 1, '[ moves to the previous frame with a different tick')
    assert.equal(await cursorNow(), `Cursor: tick ${ticks[backTarget]}`,
      'the replay cursor follows the bracket step back')
    assert.equal(await page.getByRole('tab', { name: 'Inspector', exact: true })
      .getAttribute('aria-selected'), 'true', 'the playback keys never switch tabs')
    assert.equal(replayFetches(), fetchedBefore, 'the playback keys fetch nothing new')
    // At the left edge there is no earlier tick: the bracket step stays put.
    const edgeHash = await page.evaluate(() => location.hash)
    await page.keyboard.press('[')
    await delay(150)
    assert.equal(await page.evaluate(() => location.hash), edgeHash,
      'a bracket step with no earlier tick leaves the frame where it is')

    // The slider is the timeline's third way to move frames.
    await page.locator('input[type=range]').evaluate((element, value) => {
      element.value = String(value)
      element.dispatchEvent(new Event('input', { bubbles: true }))
      element.dispatchEvent(new Event('change', { bubbles: true }))
    }, replay.frames.length - 1)
    await page.waitForFunction((frame) => location.hash.endsWith(`&frame=${frame}`), replay.frames.length)
    assert.equal(await page.locator('[data-role=frame]').innerText(), String(replay.frames.length),
      'the slider reaches the last recorded frame')

    // Reloading that hash round-trips the tab and frame exactly.
    await page.reload()
    await waitForShell(page)
    assert.equal(await page.getByRole('tab', { name: 'Inspector', exact: true }).getAttribute('aria-selected'), 'true',
      'reload keeps the tab from the hash')
    assert.equal(await page.locator('[data-role=frame]').innerText(), String(replay.frames.length),
      'reload keeps the frame from the hash')
    assert.deepEqual(pageErrors, [], 'the replay shell logs no page errors')
    assert.deepEqual(consoleErrors, [], 'the replay shell logs no console errors')
    await page.close()

    // ---- Screenshots: every tab, both viewports, both colour schemes ------
    for (const scheme of SCHEMES) {
      for (const viewport of VIEWPORTS) {
        const shotPage = await browser.newPage({
          viewport: { width: viewport.width, height: viewport.height }, colorScheme: scheme,
        })
        const errors = []
        const consoleErrors = []
        shotPage.on('pageerror', (error) => errors.push(String(error)))
        shotPage.on('console', (message) => { if (message.type() === 'error') consoleErrors.push(message.text()) })
        await shotPage.goto(`${origin}/#tab=overview&frame=1`)
        await waitForShell(shotPage)
        for (const entry of TABS) {
          await shotPage.getByRole('tab', { name: entry.label, exact: true }).click()
          await shotPage.locator(`#panel-${entry.slug}`).waitFor({ state: 'visible', timeout: 15000 })
          await delay(350)
          const metrics = await shotPage.evaluate(() => ({
            scrollWidth: document.body.scrollWidth,
            innerWidth: window.innerWidth,
          }))
          if (viewport.width === 390) {
            assert.ok(metrics.scrollWidth <= metrics.innerWidth,
              `no horizontal scroll on ${entry.label} at 390 px (${metrics.scrollWidth} > ${metrics.innerWidth})`)
          }
          const file = path.join(OUT, `replay-${entry.slug}-${viewport.name}-${scheme}.png`)
          await shotPage.screenshot({ path: file, fullPage: true })
          screenshots.push(file)
        }
        // The replay top bar with the frame cursor and the shortcut keys.
        const barFile = path.join(OUT, `replay-topbar-${viewport.name}-${scheme}.png`)
        await shotPage.locator('header.topbar').screenshot({ path: barFile })
        screenshots.push(barFile)
        assert.deepEqual(errors, [], `no page errors at ${viewport.name} in the ${scheme} scheme`)
        assert.deepEqual(consoleErrors, [], `no console errors at ${viewport.name} in the ${scheme} scheme`)
        await shotPage.close()
      }
    }

    // ---- Read-only network contract --------------------------------------
    const nonGet = requests.filter((request) => request.method !== 'GET')
    assert.deepEqual(nonGet, [], 'no request other than GET may reach the static server')
    assert.equal(requests.some((request) => request.path === '/replay.json'), true,
      'the viewer fetches replay.json')
    assert.equal(requests.some((request) => request.path.startsWith('/api/')), false,
      'the replay viewer never calls a simulation API')
    const unexpected = requests.filter((request) => !(
      request.path === '/' ||
      request.path === '/index.html' ||
      request.path === '/replay.json' ||
      request.path === '/favicon.ico' ||
      request.path.startsWith('/assets/')
    ))
    assert.deepEqual(unexpected, [], 'every request is a static asset or the recorded replay')

    // ---- Laboratory replay: ?replay=lab ----------------------------------
    // A separate static server keeps the default-document request log above
    // untouched: this pass proves the laboratory document loads, draws the map
    // it records, and is read with GET only.
    if (!fs.existsSync(path.join(DIST, 'replay-lab.json'))) {
      throw new Error('dist/replay-lab.json is missing; the viewer would report a load error')
    }
    const labReplay = JSON.parse(fs.readFileSync(path.join(DIST, 'replay-lab.json'), 'utf8'))
    assert.ok(Array.isArray(labReplay.frames) && labReplay.frames.length > 0,
      'the laboratory replay carries recorded frames')
    assert.ok(labReplay.map !== null && typeof labReplay.map === 'object',
      'the laboratory replay records its map')
    const labRequests = []
    const labServer = createStaticServer(labRequests)
    const labPort = await listen(labServer)
    const labOrigin = `http://127.0.0.1:${labPort}`
    try {
      const labPage = await browser.newPage({
        viewport: { width: 1440, height: 900 }, colorScheme: 'dark',
      })
      const labErrors = []
      labPage.on('pageerror', (error) => labErrors.push(String(error)))
      await labPage.goto(`${labOrigin}/?replay=lab#tab=map&frame=1`)
      await waitForShell(labPage)
      // The replay must have loaded the laboratory document, not replay.json.
      const footer = await labPage.locator('footer.footer').innerText()
      assert.ok(footer.includes('laboratory-daily-life'),
        `the laboratory replay names its exported scenario: ${footer}`)

      await labPage.getByRole('tab', { name: 'Map', exact: true }).click()
      await labPage.locator('#panel-map').waitFor({ state: 'visible', timeout: 15000 })
      // The recorded map is drawn: the canvas publishes its geometry and the
      // absent-map notice is not shown.
      await labPage.waitForFunction(() =>
        document.querySelector('.lab-map-canvas')?.hasAttribute('data-map-geometry'))
      assert.equal(await labPage.locator('[data-replay-map-status]').count(), 0,
        'the Map tab does not claim the laboratory replay records no map')
      const worldGeometry = await labGeometry(labPage)
      assert.equal(worldGeometry.mode, 'world', 'the Map tab draws the recorded world map')
      assert.ok(worldGeometry.game.width > 0 && worldGeometry.game.height > 0,
        'the recorded map has drawn geometry')

      // The quadrant keeps the uniform region paint and says why: a replay
      // records no local terrain, so none is invented.
      await labPage.getByRole('button', { name: 'Quadrant', exact: true }).click()
      await labPage.waitForFunction(() => {
        const raw = document.querySelector('.lab-map-canvas')?.getAttribute('data-map-geometry')
        return raw ? JSON.parse(raw).mode === 'quadrant' : false
      })
      const quadrantGeometry = await labGeometry(labPage)
      assert.equal(quadrantGeometry.mode, 'quadrant')
      assert.equal(quadrantGeometry.local.distinct_terrains, 0,
        'the replay paints no invented local terrain')
      assert.equal((await labPage.locator('[data-local-map-status]').innerText()).trim(),
        'local terrain not recorded in this replay',
        'the quadrant says the replay records no local terrain')
      assert.deepEqual(labErrors, [], 'the laboratory replay logs no page error')

      const labNonGet = labRequests.filter((request) => request.method !== 'GET')
      assert.deepEqual(labNonGet, [], 'no request other than GET may reach the static server')
      assert.ok(labRequests.some((request) => request.path === '/replay-lab.json'),
        'the viewer fetches replay-lab.json for ?replay=lab')
      assert.equal(labRequests.some((request) => request.path === '/replay.json'), false,
        '?replay=lab does not also fetch replay.json')
      assert.equal(labRequests.some((request) => request.path.startsWith('/api/')), false,
        'the laboratory replay viewer never calls a simulation API')
      labReplaySummary = {
        file: 'replay-lab.json',
        frames: labReplay.frames.length,
        map_drawn: true,
        local_terrain_note: true,
        non_get_requests: labNonGet.length,
        requests: labRequests.length,
      }
      await labPage.close()
    } finally {
      await new Promise((resolve) => labServer.close(resolve))
    }

    console.log(JSON.stringify({
      status: 'PASS',
      check: 'replay shell',
      tabs: TABS.map((entry) => entry.label),
      hash_round_trip: true,
      calendar: 'not recorded',
      shortcuts: ['1', '2', '3', '4', '5', '6'],
      playback_shortcuts: [' ', '.', ',', '[', ']'],
      playback_frames: { start: deepFrame, played: deepFrame + 1, paused: pausedFrame,
        tick_step: backTarget + 1 },
      frames_moved: [deepFrame, deepFrame + 1, replay.frames.length],
      non_get_requests: nonGet.length,
      replay_requests: requests.filter((request) => request.path === '/replay.json').length,
      api_requests: 0,
      horizontal_overflow_390: false,
      console_errors: [],
      page_errors: [],
      lab_replay: labReplaySummary,
      screenshots: screenshots.length,
      out: OUT,
    }))
  } finally {
    if (browser) await browser.close()
    await new Promise((resolve) => server.close(resolve))
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
