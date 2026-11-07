/**
 * Real-browser checks for the live shell's navigation contract: the active tab
 * lives in the URL hash, keyboard shortcuts work and are ignored while typing,
 * and a shortcut never mutates canonical state it should not touch.
 *
 * Run: node scripts/live-shell-smoke.cjs
 */
const assert = require('node:assert/strict')
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

const SHOTS = '/tmp/opencode/data-calendar-shots'
const VIEWPORTS = [
  { name: '1440x900', width: 1440, height: 900 },
  { name: '390x844', width: 390, height: 844 },
]
const SCHEMES = ['light', 'dark']

const TABS = [
  ['1', 'Overview', 'overview'],
  ['2', 'Map', 'map'],
  ['3', 'People', 'people'],
  ['4', 'Economy', 'economy'],
  ['5', 'Institutions', 'institutions'],
  ['6', 'Events', 'events'],
  ['7', 'Debug', 'debug'],
]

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

async function main() {
  const root = path.resolve(__dirname, '../../..')
  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'),
    ['--port', String(port), '--population', '8', '--static-root', path.resolve(__dirname, '../dist')],
    { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  let stderr = ''
  server.stderr.setEncoding('utf8')
  server.stderr.on('data', (data) => { stderr += data })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => (await fetch(`${origin}/api/v1/simulation/state`)).json()

  let browser
  try {
    await eventually(state, (value) => value.tick === 0, 'listener startup')
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    const page = await browser.newPage({ viewport: { width: 1280, height: 1000 } })
    const pageErrors = []
    const posts = []
    page.on('pageerror', (error) => pageErrors.push(String(error)))
    page.on('request', (request) => { if (request.method() === 'POST') posts.push(request.url()) })

    // A deep link must open the tab named in the hash.
    await page.goto(`${origin}/?mode=live#tab=institutions`)
    await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
    await delay(700)
    assert.equal(await page.locator('#panel-institutions').isVisible(), true, 'deep link opens its tab')
    assert.equal(await page.getByRole('tab', { name: 'Institutions', exact: true }).getAttribute('aria-selected'), 'true')

    // Alt-free digit shortcuts switch tabs and update the hash.
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    const hashBefore = posts.length
    for (const [digit, label, slug] of TABS) {
      await page.keyboard.press(digit)
      await page.waitForFunction((name) => location.hash === `#tab=${name}`, slug)
      assert.equal(await page.locator(`#panel-${slug}`).isVisible(), true, `${label} panel visible`)
      assert.equal(await page.getByRole('tab', { name: label, exact: true }).getAttribute('aria-selected'), 'true')
    }
    assert.equal(posts.length, hashBefore, 'tab switching must not submit a command')

    // Shortcuts are ignored while focus is in a field.
    await page.keyboard.press('7')
    await page.waitForFunction(() => location.hash === '#tab=debug')
    const field = page.getByLabel('Ticks (1–100)', { exact: true })
    await field.focus()
    await page.keyboard.press('3')
    await delay(150)
    assert.equal(await page.evaluate(() => location.hash), '#tab=debug', 'typing a digit in a field must not switch tabs')
    await field.fill('10')

    // Space toggles playback and the period steps exactly one tick.
    const before = await state()
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.keyboard.press('.')
    const stepped = await eventually(state, (value) => value.tick === before.tick + 1, 'period steps one tick')
    assert.equal(stepped.tick, before.tick + 1)
    await page.keyboard.press(' ')
    const running = await eventually(state, (value) => value.running === true, 'space starts playback')
    assert.equal(running.running, true)
    // Press again only once the page itself shows Running, as a person would.
    // Every control carries the state version the page last saw, and a running
    // simulation advances it each tick, so the server may refuse the pause as a
    // version conflict (the page says so and never retries). The person then
    // presses again; the assertion is still that space pauses playback.
    await page.locator('.topbar__state[data-running="true"]').waitFor({ timeout: 10000 })
    // The server now accepts a pause whose version is stale only by autonomous
    // ticks (revision is between the last applied control and the current one),
    // so the first press while Running must pause. No retry loop: a refusal here
    // is a real defect.
    await page.keyboard.press(' ')
    const paused = await eventually(state, (value) => value.running === false, 'the first space press pauses playback', 5000)
    assert.equal(paused.running, false, 'the first space press pauses playback')

    // A modified digit belongs to the browser, not the shell.
    const hashNow = await page.evaluate(() => location.hash)
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.keyboard.press('Control+1')
    await delay(150)
    assert.equal(await page.evaluate(() => location.hash), hashNow, 'Ctrl+1 must not be treated as a shortcut')

    // The tab strip is keyboard reachable and announces the active tab.
    await page.getByRole('tab', { name: 'Events', exact: true }).focus()
    await page.keyboard.press('Enter')
    await page.waitForFunction(() => location.hash === '#tab=events')

    // The "Only records at cursor" filter is hash state and cannot outlive the
    // cursor: clearing the cursor turns it off and returns every record.
    const postsBeforeFilter = posts.length
    await page.goto(`${origin}/?mode=live#tab=economy&tick=12&onlyAtCursor=1`)
    await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
    await delay(600)
    const cursorFilter = page.locator('#panel-economy')
      .getByLabel('Only records at cursor', { exact: true })
    assert.equal(await cursorFilter.isChecked(), true, 'the hash restores the cursor filter')
    await page.getByRole('button', { name: 'Clear cursor', exact: true }).click()
    await eventually(() => page.evaluate(() => location.hash),
      (value) => value.startsWith('#tab=economy') && !value.includes('onlyAtCursor'),
      'clearing the cursor clears the filter')
    assert.equal(await cursorFilter.isChecked(), false, 'clearing the cursor turns the filter off')
    assert.equal(await cursorFilter.isDisabled(), true, 'the filter is unusable without a cursor')
    assert.equal(posts.length, postsBeforeFilter, 'the filter never submits a command')

    // Shift+[ steps the cursor exactly one tick, past the oldest tick the
    // returned event window still carries. The window is bounded, so that tick
    // is unknown, not "0 records": the chip and the tab count must say so.
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.getByLabel('Ticks (1–100)', { exact: true }).fill('100')
    await page.getByRole('button', { name: '+N ticks', exact: true }).click()
    await eventually(state, (value) => value.tick >= 99, 'the first 100-tick step')
    await page.getByRole('button', { name: '+N ticks', exact: true }).click()
    const pumped = await eventually(state,
      (value) => value.tick >= 199 && Array.isArray(value.events) && value.events.length > 0,
      'the returned event window fills past tick zero')
    const returnedTicks = pumped.events
      .map((event) => event.tick)
      .filter((tick) => typeof tick === 'number')
    assert.ok(returnedTicks.length > 0, 'the returned window still records events')
    const oldestReturned = Math.min(...returnedTicks)
    assert.ok(oldestReturned > 0, 'the bounded window no longer starts at tick zero')
    await eventually(() => page.locator('.topbar__tick strong').first().innerText(),
      (text) => Number(text) >= 199, 'the page renders the pumped tick')

    await page.locator('body').click({ position: { x: 5, y: 5 } })
    await page.keyboard.press('1')
    await page.waitForFunction(() => location.hash.startsWith('#tab=overview'))
    await page.locator('body').click({ position: { x: 5, y: 5 } })
    const postsBeforeCursor = posts.length
    // `]` jumps to the oldest tick with a recorded event, then Shift+[ steps one
    // tick below it. Both are presentation only: no command, no request but GETs.
    // That tick predates the returned window, so the page reads it through
    // GET /api/v1/events. First the read is made to fail: the tick is then
    // unknown, and the chip and the tab count must keep the window notice and
    // never show a zero. Then the read is allowed and the real count replaces it.
    const historyRoute = '**/api/v1/events?**'
    await page.route(historyRoute, (route) => route.fulfill({
      status: 503, contentType: 'application/json',
      body: JSON.stringify({ error: { code: 'SMOKE_HISTORY_DOWN', message: 'history read refused by the smoke' } }),
    }))
    await page.keyboard.press(']')
    await page.waitForFunction(() => /(?:^|[&#])tick=\d+/.test(location.hash))
    await page.keyboard.down('Shift')
    await page.keyboard.press('[')
    await page.keyboard.up('Shift')
    const chip = await eventually(() => page.locator('.topbar__cursor').textContent(),
      (text) => (text ?? '').includes('is older than the returned event window') &&
        (text ?? '').includes('The history read failed'),
      'shift+[ past the window with a failed history read keeps the notice')
    const notice = /is older than the returned event window \(oldest (\d+)\)/.exec(chip ?? '')
    assert.ok(notice, `the top bar chip names the oldest returned tick: ${chip}`)
    const noticeOldest = Number(notice[1])
    const steppedHash = new URLSearchParams((await page.evaluate(() => location.hash)).slice(1))
    assert.equal(steppedHash.get('tab'), 'overview', 'stepping the cursor keeps the active tab')
    assert.equal(Number(steppedHash.get('tick')), noticeOldest - 1,
      'shift+[ steps the cursor exactly one tick, never further')
    const steppedCount = await page.locator('#panel-overview .cursor-count').textContent()
    assert.ok((steppedCount ?? '').includes(
      `is older than the returned event window (oldest ${noticeOldest})`),
      `the tab count repeats the window boundary: ${steppedCount}`)
    assert.ok(!(steppedCount ?? '').includes('0 records'),
      'the count is never a zero a failed read cannot justify')

    // The per-group lines inside the panels share that honesty. Under the same
    // forced history-read failure, a group whose rows are not in the returned
    // window says it is unknown, not none, and never claims it recorded no
    // record at that tick. The hash reopens the same recorded state.
    const groupPage = await browser.newPage({ viewport: { width: 1280, height: 1000 } })
    const groupErrors = []
    groupPage.on('pageerror', (error) => groupErrors.push(String(error)))
    await groupPage.route(historyRoute, (route) => route.fulfill({
      status: 503, contentType: 'application/json',
      body: JSON.stringify({ error: { code: 'SMOKE_HISTORY_DOWN', message: 'history read refused by the smoke' } }),
    }))
    await groupPage.goto(`${origin}/?mode=live#tab=economy&tick=${noticeOldest - 1}&onlyAtCursor=1`)
    await groupPage.waitForFunction(() => (document.querySelector('.topbar__cursor')
      ?.textContent ?? '').includes('The history read failed'), { timeout: 20000 })
    await eventually(() => groupPage.locator('#panel-economy .unknown-note').allTextContents(),
      (texts) => texts.some((text) => /The .+ at tick \d+ is unknown, not none:/.test(text)),
      'the economy panel words an empty group as unknown, not none')
    const groupLines = await groupPage.locator('#panel-economy p').allTextContents()
    assert.ok(!groupLines.some((text) => /No [^\n]* at tick \d+/.test(text)),
      `no per-group line claims the group recorded nothing at the tick: ${
        groupLines.filter((text) => /No [^\n]* at tick \d+/.test(text)).join(' | ')}`)
    assert.deepEqual(groupErrors, [], 'no page errors on the per-group notice page')
    await groupPage.close()

    await page.unroute(historyRoute)
    // Shift+] steps back to the oldest returned tick and the plain count returns.
    await page.keyboard.down('Shift')
    await page.keyboard.press(']')
    await page.keyboard.up('Shift')
    await eventually(() => page.locator('.topbar__cursor').textContent(),
      (text) => (text ?? '').includes('Cursor: tick') && !(text ?? '').includes('older than'),
      'shift+] steps back into the window')
    // With the history route available, the same older tick is read and its
    // real count replaces the notice.
    const historyReads = []
    const onHistory = (request) => {
      const url = new URL(request.url())
      if (url.pathname === '/api/v1/events') historyReads.push({ method: request.method(), tick: url.searchParams.get('from_tick') })
    }
    page.on('request', onHistory)
    await page.keyboard.down('Shift')
    await page.keyboard.press('[')
    await page.keyboard.up('Shift')
    const readCount = await eventually(() => page.locator('#panel-overview .cursor-count').textContent(),
      (text) => /\d+ records? at tick/.test(text ?? '') && !(text ?? '').includes('older than'),
      'the older tick is read and shows its real count')
    assert.match(readCount ?? '', new RegExp(`records? at tick ${noticeOldest - 1}\\b`),
      `the count names the stepped tick: ${readCount}`)
    page.off('request', onHistory)
    assert.ok(historyReads.length > 0, 'the older tick was read through GET /api/v1/events')
    assert.ok(historyReads.every((read) => read.method === 'GET'), 'history reads are GET only')
    assert.equal(posts.length, postsBeforeCursor, 'cursor stepping must not submit a command')

    // The snapshot's validated calendar puts day and hour beside the tick, and
    // the cursor chip carries the same clock for the selected tick. Both are
    // presentation only: no request and no command.
    const tickLine = await eventually(() => page.locator('.topbar__tick').innerText(),
      (text) => /Day\s*\d+/i.test(text) && /\d{2}:00/.test(text),
      'the live top bar derives day and hour from the snapshot calendar')
    assert.ok(!tickLine.includes('calendar not recorded'),
      `the live snapshot records a calendar: ${tickLine}`)
    const cursorLine = await page.locator('.topbar__cursor').innerText()
    assert.match(cursorLine, /Cursor: tick \d+ · Day \d+ · \d{2}:00/,
      `the cursor chip carries the day and hour: ${cursorLine}`)
    assert.equal(posts.length, postsBeforeCursor, 'the calendar never submits a command')

    // The two B screenshots: the top bar chip carrying the same window notice,
    // at both sizes and both colour schemes. The hash sets the cursor, so each
    // page reopens the same recorded state without pressing a key.
    fs.mkdirSync(SHOTS, { recursive: true })
    const shots = []
    for (const scheme of SCHEMES) {
      for (const viewport of VIEWPORTS) {
        const shotPage = await browser.newPage({
          viewport: { width: viewport.width, height: viewport.height }, colorScheme: scheme,
        })
        const shotErrors = []
        shotPage.on('pageerror', (error) => shotErrors.push(String(error)))
        // The notice is shown only for a failed read, so each shot page refuses it.
        await shotPage.route(historyRoute, (route) => route.fulfill({
          status: 503, contentType: 'application/json',
          body: JSON.stringify({ error: { code: 'SMOKE_HISTORY_DOWN', message: 'history read refused by the smoke' } }),
        }))
        await shotPage.goto(`${origin}/?mode=live#tab=overview&tick=${noticeOldest - 1}`)
        await shotPage.waitForFunction(() => (document.querySelector('.topbar__cursor')
          ?.textContent ?? '').includes('The history read failed'), { timeout: 20000 })
        await delay(350)
        const file = path.join(SHOTS,
          `live-topbar-notice-failed-read-${viewport.width}x${viewport.height}-${scheme}.png`)
        await shotPage.screenshot({ path: file })
        shots.push(file)
        assert.deepEqual(shotErrors, [], `no page errors in the ${scheme} shot at ${viewport.name}`)
        await shotPage.close()
      }
    }

    // Calendar screenshots: the live top bar with day and hour, plus the cursor
    // chip for the oldest returned tick, at both sizes and both colour schemes.
    for (const scheme of SCHEMES) {
      for (const viewport of VIEWPORTS) {
        const shotPage = await browser.newPage({
          viewport: { width: viewport.width, height: viewport.height }, colorScheme: scheme,
        })
        const shotErrors = []
        shotPage.on('pageerror', (error) => shotErrors.push(String(error)))
        await shotPage.goto(`${origin}/?mode=live#tab=overview&tick=${noticeOldest}`)
        await shotPage.waitForFunction(() => {
          const tick = document.querySelector('.topbar__tick')?.textContent ?? ''
          const chip = document.querySelector('.topbar__cursor')?.textContent ?? ''
          return tick.includes('Day') && /\d{2}:00/.test(tick) &&
            chip.includes('Cursor: tick') && chip.includes('Day') && /\d{2}:00/.test(chip)
        }, { timeout: 20000 })
        await delay(350)
        const barFile = path.join(SHOTS,
          `live-topbar-calendar-${viewport.width}x${viewport.height}-${scheme}.png`)
        await shotPage.locator('header.topbar').screenshot({ path: barFile })
        const chipFile = path.join(SHOTS,
          `live-cursor-chip-${viewport.width}x${viewport.height}-${scheme}.png`)
        await shotPage.locator('.topbar__cursor').screenshot({ path: chipFile })
        shots.push(barFile, chipFile)
        assert.deepEqual(shotErrors, [],
          `no page errors in the ${scheme} calendar shot at ${viewport.name}`)
        await shotPage.close()
      }
    }

    assert.deepEqual(pageErrors, [])
    console.log(JSON.stringify({ status: 'PASS', tabs: TABS.length, deep_link: true,
      ignored_in_field: true, space_toggle: true, period_step: true,
      modified_key_ignored: true, cursor_filter: true, shift_bracket_step: true,
      cursor_window_notice: noticeOldest, oldest_returned: oldestReturned,
      calendar_day_hour: true, navigation_mutations: 0, screenshots: shots, page_errors: pageErrors }))
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (stderr && process.env.FDE_VERBOSE) process.stderr.write(stderr)
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
