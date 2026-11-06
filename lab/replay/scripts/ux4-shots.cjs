/**
 * Round-4 measurement and screenshot harness (part A: theme + short Debug tab).
 *
 * Starts the real server against the built static root, advances it to a tick,
 * and then:
 * - measures every live tab the same way round 1 did: `document.body.scrollHeight`
 *   at 1440 px wide with the tab open, plus horizontal overflow at 390 px;
 * - captures Economy, Institutions and Debug at 1440x900 and 390x844 in both
 *   colour schemes (Playwright `colorScheme`), with the cursor set and, when the
 *   build has it, the "Only records at cursor" toggle on.
 *
 * Usage: node scripts/ux4-shots.cjs --label before|after [--ticks 12]
 *        [--out DIR] [--measure-only]
 *
 * Output: PNG files in /tmp/opencode/ux4-ux-theme-debug-shots and the matching
 * `<label>--metrics.json` in /tmp/opencode/ux4-metrics (the shots directory stays
 * PNG-only).
 */
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

const TABS = ['Overview', 'Map', 'People', 'Economy', 'Institutions', 'Events', 'Debug']
const SHOT_TABS = ['Economy', 'Institutions', 'Debug']
const VIEWPORTS = [
  { name: '1440x900', width: 1440, height: 900 },
  { name: '390x844', width: 390, height: 844 },
]
const SCHEMES = ['light', 'dark']

function argument(name, fallback) {
  const index = process.argv.indexOf(`--${name}`)
  return index === -1 ? fallback : process.argv[index + 1]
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
    try { last = await read(); if (predicate(last)) return last } catch { /* bounded wait */ }
    await delay(100)
  }
  throw new Error(`Timed out: ${description}; last=${JSON.stringify(last)}`)
}

/** Open a live tab and wait until its panel is the visible one. */
async function openTab(page, name) {
  await page.getByRole('tab', { name, exact: true }).click()
  await page.locator(`#panel-${name.toLowerCase()}`).waitFor({ state: 'visible', timeout: 15000 })
}

async function metrics(page) {
  return page.evaluate(() => ({
    scrollHeight: document.body.scrollHeight,
    scrollWidth: document.body.scrollWidth,
    innerWidth: window.innerWidth,
    hash: window.location.hash,
  }))
}

async function main() {
  const label = argument('label', 'run')
  const ticks = Number(argument('ticks', '12'))
  const out = path.resolve(argument('out', '/tmp/opencode/ux4-ux-theme-debug-shots'))
  const metricsOut = path.resolve(argument('metrics-out', '/tmp/opencode/ux4-metrics'))
  const measureOnly = process.argv.includes('--measure-only')
  const root = path.resolve(__dirname, '../../..')
  const staticRoot = path.resolve(__dirname, '../dist')
  fs.mkdirSync(out, { recursive: true })
  fs.mkdirSync(metricsOut, { recursive: true })

  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'),
    ['--port', String(port), '--population', '30', '--seed', '42011', '--static-root', staticRoot],
    { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  let stderr = ''
  server.stderr.setEncoding('utf8')
  server.stderr.on('data', (data) => { stderr += data })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => (await fetch(`${origin}/api/v1/simulation/state`)).json()

  const records = []
  const files = []
  let browser
  try {
    const initial = await eventually(state, (value) => value.tick === 0, 'listener startup')
    if (ticks > 0) {
      const response = await fetch(`${origin}/api/v1/simulation/step`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-FDE-Lab': '1' },
        body: JSON.stringify({ schema_version: 1, request_id: `ux4-shots-${Date.now()}`,
          expected_instance_id: initial.instance_id, expected_state_version: initial.state_version, ticks }),
      })
      if (!response.ok) throw new Error(`Step HTTP ${response.status}: ${await response.text()}`)
      await eventually(state, (value) => value.tick === ticks, `${ticks} ticks`)
    }

    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })

    // Height per tab, the round-1 measurement: body.scrollHeight, 1440 px wide.
    const desk = await browser.newPage({
      viewport: { width: 1440, height: 900 }, deviceScaleFactor: 1, colorScheme: 'light',
    })
    const deskErrors = []
    desk.on('pageerror', (error) => deskErrors.push(String(error)))
    await desk.goto(`${origin}/?mode=live`)
    await desk.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
    await delay(800)
    for (const tab of TABS) {
      await openTab(desk, tab)
      await delay(450)
      records.push({ label, viewport: '1440x900', tab, ticks, ...(await metrics(desk)) })
    }
    if (deskErrors.length > 0) throw new Error(`page errors: ${deskErrors.join('; ')}`)
    await desk.close()

    if (!measureOnly) {
      const cursor = ticks
      for (const viewport of VIEWPORTS) {
        for (const colorScheme of SCHEMES) {
          const page = await browser.newPage({
            viewport: { width: viewport.width, height: viewport.height },
            deviceScaleFactor: 1, colorScheme,
          })
          const errors = []
          page.on('pageerror', (error) => errors.push(String(error)))
          await page.goto(`${origin}/?mode=live#tab=economy&tick=${cursor}`)
          await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
          await delay(700)

          const capture = async (name, { fullPage = false } = {}) => {
            const file = path.join(out, `${label}--${name}--${viewport.name}--${colorScheme}.png`)
            await page.evaluate(() => window.scrollTo(0, 0))
            await delay(150)
            await page.screenshot({ path: file, fullPage })
            files.push(path.basename(file))
          }
          const toggle = (panel) => page.locator(`#panel-${panel}`)
            .getByLabel('Only records at cursor', { exact: true })

          // Economy: the dense ledger first, then the same tab at the cursor.
          await page.getByText('Accounts, ledger, capacity and logistics', { exact: true }).click()
          await delay(300)
          await capture('economy-all-records')
          await capture('economy-all-records-full', { fullPage: true })
          if (await toggle('economy').count() > 0) await toggle('economy').check()
          await delay(300)
          await capture('economy-at-cursor')

          // Institutions: dense records, then the cursor filter.
          await openTab(page, 'Institutions')
          await delay(500)
          if (await toggle('institutions').count() > 0) await toggle('institutions').uncheck()
          await page.evaluate(() => {
            for (const details of document.querySelectorAll('details.disclosure')) details.open = true
          })
          await delay(350)
          await capture('institutions-all-records')
          await capture('institutions-all-records-full', { fullPage: true })
          if (await toggle('institutions').count() > 0) await toggle('institutions').check()
          await delay(300)
          await capture('institutions-at-cursor')

          // Debug: every group collapsed is the target state.
          await openTab(page, 'Debug')
          await delay(500)
          await capture('debug')
          await capture('debug-full', { fullPage: true })

          const hash = await page.evaluate(() => window.location.hash)
          if (!hash.includes(`tick=${cursor}`)) throw new Error(`cursor missing from hash: ${hash}`)
          if (errors.length > 0) throw new Error(`page errors: ${errors.join('; ')}`)
          await page.close()
        }
      }

      // Phone overflow per tab, with the cursor set: no horizontal scroll.
      for (const tab of TABS) {
        const page = await browser.newPage({
          viewport: { width: 390, height: 844 }, deviceScaleFactor: 1, colorScheme: 'light',
        })
        await page.goto(`${origin}/?mode=live#tab=${tab.toLowerCase()}&tick=${ticks}`)
        await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
        await delay(700)
        await openTab(page, tab)
        await delay(350)
        records.push({ label, viewport: '390x844', tab, ticks, ...(await metrics(page)) })
        await page.close()
      }
    }
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (stderr && process.env.FDE_VERBOSE) process.stderr.write(stderr)
  }

  const file = path.join(metricsOut, `${label}--metrics.json`)
  fs.writeFileSync(file, JSON.stringify(records, null, 2))
  for (const record of records) {
    console.log(`${record.viewport.padEnd(9)} ${record.tab.padEnd(13)} t${String(record.ticks).padEnd(3)} ` +
      `height=${String(record.scrollHeight).padEnd(7)} ` +
      `overflow=${record.scrollWidth > record.innerWidth ? `${record.scrollWidth - record.innerWidth}px` : 'none'}`)
  }
  console.log(JSON.stringify({ status: 'PASS', label, out, metrics: file, files: files.sort() }))
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
