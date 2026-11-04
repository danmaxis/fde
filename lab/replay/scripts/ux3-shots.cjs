/**
 * Round-3 screenshot harness: Economy and Institutions with a shared tick
 * cursor set, plus the top bar chip, at desktop and phone widths.
 *
 * Run: node scripts/ux3-shots.cjs (from lab/replay)
 */
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

const OUT = '/tmp/opencode/ux3-shots'
const CURSOR = 12
const VIEWPORTS = [
  { name: '1440x900', width: 1440, height: 900 },
  { name: '390x844', width: 390, height: 844 },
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
  fs.mkdirSync(OUT, { recursive: true })
  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'),
    ['--port', String(port), '--population', '8', '--seed', '42', '--laboratory-kind', 'fde15',
      '--static-root', path.resolve(__dirname, '../dist')],
    { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => (await fetch(`${origin}/api/v1/simulation/state`)).json()

  let browser
  try {
    const initial = await eventually(state, (value) => value.tick === 0, 'listener startup')
    const response = await fetch(`${origin}/api/v1/simulation/step`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-FDE-Lab': '1' },
      body: JSON.stringify({ schema_version: 1, request_id: 'ux3-shots-step',
        expected_instance_id: initial.instance_id, expected_state_version: initial.state_version,
        ticks: CURSOR }),
    })
    if (!response.ok) throw new Error(`Step HTTP ${response.status}: ${await response.text()}`)
    await eventually(state, (value) => value.tick === CURSOR, `${CURSOR} ticks`)

    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    for (const viewport of VIEWPORTS) {
      const page = await browser.newPage({ viewport: { width: viewport.width, height: viewport.height },
        deviceScaleFactor: 1 })
      const errors = []
      page.on('pageerror', (error) => errors.push(String(error)))

      // Economy with the cursor set: open the account/ledger group and scroll the
      // first marked row into view so the outline and "at cursor" text are visible.
      await page.goto(`${origin}/?mode=live#tab=economy&tick=${CURSOR}`)
      await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
      await delay(700)
      await page.getByText('Accounts, ledger, capacity and logistics', { exact: true }).click()
      await delay(300)
      const nested = await page.evaluate(() => document.querySelectorAll('button button').length)
      if (nested > 0) throw new Error(`Economy renders ${nested} nested button(s)`)
      const marked = page.locator('[data-cursor="true"]:visible').first()
      if (await marked.count() > 0) await marked.scrollIntoViewIfNeeded()
      await delay(200)
      await page.screenshot({ path: path.join(OUT, `economy-${viewport.name}.png`) })
      await page.locator('header.topbar').screenshot({ path: path.join(OUT, `topbar-${viewport.name}.png`) })

      // Institutions with the same cursor: open the disclosures so filings,
      // findings and order rows are visible, then show a marked row.
      await page.goto(`${origin}/?mode=live#tab=institutions&tick=${CURSOR}`)
      await page.waitForFunction(() => document.querySelector('[role=tablist]') !== null)
      await delay(700)
      await page.evaluate(() => {
        for (const details of document.querySelectorAll('details.disclosure')) details.open = true
      })
      await delay(300)
      const nestedInstitutions = await page.evaluate(() => document.querySelectorAll('button button').length)
      if (nestedInstitutions > 0) throw new Error(`Institutions renders ${nestedInstitutions} nested button(s)`)
      const instMarked = page.locator('[data-cursor="true"]:visible').first()
      if (await instMarked.count() > 0) await instMarked.scrollIntoViewIfNeeded()
      await delay(200)
      await page.screenshot({ path: path.join(OUT, `institutions-${viewport.name}.png`) })

      const hash = await page.evaluate(() => window.location.hash)
      if (!hash.includes(`tick=${CURSOR}`)) throw new Error(`cursor missing from hash: ${hash}`)
      if (errors.length > 0) throw new Error(`page errors: ${errors.join('; ')}`)
      await page.close()
    }
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
  }
  console.log(JSON.stringify({ status: 'PASS', out: OUT, cursor: CURSOR,
    files: fs.readdirSync(OUT).filter((name) => name.endsWith('.png')).sort() }))
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
