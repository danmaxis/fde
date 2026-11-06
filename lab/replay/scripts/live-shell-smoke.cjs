/**
 * Real-browser checks for the live shell's navigation contract: the active tab
 * lives in the URL hash, keyboard shortcuts work and are ignored while typing,
 * and a shortcut never mutates canonical state it should not touch.
 *
 * Run: node scripts/live-shell-smoke.cjs
 */
const assert = require('node:assert/strict')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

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

    assert.deepEqual(pageErrors, [])
    console.log(JSON.stringify({ status: 'PASS', tabs: TABS.length, deep_link: true,
      ignored_in_field: true, space_toggle: true, period_step: true,
      modified_key_ignored: true, cursor_filter: true, navigation_mutations: 0,
      page_errors: pageErrors }))
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (stderr && process.env.FDE_VERBOSE) process.stderr.write(stderr)
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
