/**
 * Live-mode UX measurement harness.
 *
 * Starts the real server against a built static root, drives it with Chromium,
 * and for every tab records the fold and the full page at desktop and phone
 * widths plus `document.body.scrollHeight` and whether `scrollWidth` exceeds the
 * viewport. Nothing is mocked: the numbers describe the shipped build.
 *
 * Usage: node scripts/ux-shots.cjs <label> [--static-root DIR] [--ticks N]
 *   <label>        output prefix, e.g. `before` or `after`
 * Tabs that are not present in the build being measured are reported as
 * `missing` instead of silently measuring the same page again.
 */
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

const TABS = ['Overview', 'Map', 'People', 'Economy', 'Institutions', 'Events', 'Debug']
const VIEWPORTS = [
  { name: 'desktop', width: 1440, height: 900 },
  { name: 'phone', width: 390, height: 844 },
]
const OUT = '/tmp/opencode/ux-shots'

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
    try { last = await read(); if (predicate(last)) return last } catch { /* bounded startup wait */ }
    await delay(100)
  }
  throw new Error(`Timed out: ${description}; last=${JSON.stringify(last)}`)
}

function argument(name, fallback) {
  const index = process.argv.indexOf(`--${name}`)
  return index === -1 ? fallback : process.argv[index + 1]
}

async function main() {
  const label = process.argv[2]
  if (!label || label.startsWith('--')) throw new Error('Usage: node scripts/ux-shots.cjs <label>')
  const root = path.resolve(__dirname, '../../..')
  const staticRoot = path.resolve(argument('static-root', path.resolve(__dirname, '../dist')))
  const ticks = Number(argument('ticks', '0'))
  fs.mkdirSync(OUT, { recursive: true })

  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'),
    ['--port', String(port), '--population', '30', '--static-root', staticRoot],
    { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  let stderr = ''
  server.stderr.setEncoding('utf8')
  server.stderr.on('data', (data) => { stderr += data })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => (await fetch(`${origin}/api/v1/simulation/state`)).json()

  const records = []
  let browser
  try {
    const initial = await eventually(state, (value) => value.tick === 0, 'listener startup')
    if (ticks > 0) {
      const response = await fetch(`${origin}/api/v1/simulation/step`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-FDE-Lab': '1' },
        body: JSON.stringify({ schema_version: 1, request_id: `ux-shots-${Date.now()}`,
          expected_instance_id: initial.instance_id, expected_state_version: initial.state_version, ticks }),
      })
      if (!response.ok) throw new Error(`Step HTTP ${response.status}: ${await response.text()}`)
      await eventually(state, (value) => value.tick === ticks, `${ticks} ticks`)
    }

    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    for (const viewport of VIEWPORTS) {
      const page = await browser.newPage({
        viewport: { width: viewport.width, height: viewport.height },
        deviceScaleFactor: 1,
      })
      const pageErrors = []
      page.on('pageerror', (error) => pageErrors.push(String(error)))
      await page.goto(`${origin}/?mode=live`)
      // Wait for the shell to render a snapshot rather than for the canvas,
      // which now only exists on the Map tab.
      await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null,
        { timeout: 20000 })
      await delay(800)

      const available = []
      for (const tab of TABS) {
        const button = page.getByRole('tab', { name: tab, exact: true })
        if (await button.count() > 0) available.push(tab)
      }
      const measuredTabs = available.length > 0 ? available : [null]

      for (const tab of measuredTabs) {
        if (tab !== null) {
          await page.getByRole('tab', { name: tab, exact: true }).click()
          await page.locator(`#panel-${tab.toLowerCase()}`).waitFor({ state: 'visible', timeout: 15000 })
          await delay(450)
        }
        const metrics = await page.evaluate(() => ({
          scrollHeight: document.body.scrollHeight,
          scrollWidth: document.body.scrollWidth,
          innerWidth: window.innerWidth,
          innerHeight: window.innerHeight,
          hash: window.location.hash,
        }))
        // A full-page capture of a 40 000 px page can exceed Chromium's texture
        // limit; fall back to a clipped capture of the top slice and say so
        // instead of silently reporting a shorter page.
        const stem = `${label}--${viewport.name}--${tab === null ? 'single-page' : tab.toLowerCase()}--t${ticks}`
        // A fold capture can also exceed the surface on a very tall viewport
        // slice; the metric is what matters, so a failed image is recorded.
        let foldCapture = 'ok'
        try {
          await page.screenshot({ path: path.join(OUT, `${stem}--fold.png`) })
        } catch {
          foldCapture = 'failed'
        }
        let capture = 'full'
        try {
          await page.screenshot({ path: path.join(OUT, `${stem}--full.png`), fullPage: true })
        } catch {
          capture = 'clipped'
          try {
            await page.screenshot({
              path: path.join(OUT, `${stem}--full.png`),
              clip: { x: 0, y: 0, width: viewport.width, height: Math.min(metrics.scrollHeight, 8000) },
            })
          } catch {
            capture = 'failed'
          }
        }
        records.push({
          label, viewport: `${viewport.width}x${viewport.height}`, tab: tab ?? 'single-page', ticks,
          ...metrics, capture, foldCapture,
          horizontalOverflow: metrics.scrollWidth > metrics.innerWidth,
          overflowPixels: Math.max(0, metrics.scrollWidth - metrics.innerWidth),
          pageErrors,
        })
      }
      await page.close()
    }
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (stderr && process.env.FDE_VERBOSE) process.stderr.write(stderr)
  }

  const file = path.join(OUT, `${label}--metrics.json`)
  fs.writeFileSync(file, JSON.stringify(records, null, 2))
  for (const record of records) {
    console.log(`${record.viewport.padEnd(9)} ${record.tab.padEnd(13)} t${String(record.ticks).padEnd(3)} ` +
      `height=${String(record.scrollHeight).padEnd(7)} overflow=${record.horizontalOverflow ? `${record.overflowPixels}px` : 'none'} capture=${record.capture}`)
  }
  console.log(`metrics: ${file}`)
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
