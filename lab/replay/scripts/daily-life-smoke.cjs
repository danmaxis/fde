/** Real listener + Chromium acceptance for the repaired daily-life laboratory. */
const assert = require('node:assert/strict')
const net = require('node:net')
const path = require('node:path')
const fs = require('node:fs')
const { spawn, spawnSync } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')
const { openTab } = require('./tab-nav.cjs')

async function eventually(read, accept, label) {
  const deadline = Date.now() + 30000
  let last
  while (Date.now() < deadline) {
    try { last = await read(); if (accept(last)) return last } catch { /* bounded startup/render wait */ }
    await delay(100)
  }
  throw new Error(`Timed out: ${label}; last=${JSON.stringify(last)}`)
}

async function main() {
  const root = path.resolve(__dirname, '../../..')
  let staticRoot = process.env.FDE_STATIC_ROOT
  if (!staticRoot) {
    fs.mkdirSync(path.join(root, 'target'), { recursive: true })
    staticRoot = fs.mkdtempSync(path.join(root, 'target/daily-life-smoke-ui-'))
    const build = spawnSync('npm', ['run', 'build', '--', '--outDir', staticRoot], {
      cwd: path.resolve(__dirname, '..'), encoding: 'utf8', timeout: 180000,
    })
    assert.equal(build.status, 0, build.stderr || build.stdout)
  }
  const listener = net.createServer()
  await new Promise((resolve) => listener.listen(0, '127.0.0.1', resolve))
  const port = listener.address().port
  await new Promise((resolve) => listener.close(resolve))
  const kind = process.env.FDE_SMOKE_KIND || 'daily_life'
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'), [
    '--port', String(port), '--seed', '1517', '--population', '30',
    '--laboratory-kind', kind, '--static-root', path.resolve(staticRoot),
    '--max-snapshot-bytes', '33554432', '--max-history-bytes', '134217728',
  ], { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
  let stderr = ''
  server.stderr.setEncoding('utf8')
  server.stderr.on('data', (data) => { stderr += data })
  let launchError
  server.on('error', (error) => { launchError = error })
  const exited = new Promise((resolve) => server.once('close', resolve))
  const origin = `http://127.0.0.1:${port}`
  const state = async () => {
    if (launchError) throw launchError
    if (server.exitCode !== null) throw new Error(`Server exited: ${stderr}`)
    const response = await fetch(`${origin}/api/v1/simulation/state`)
    assert.equal(response.status, 200)
    return response.json()
  }
  let browser
  try {
    const initial = await eventually(state, (s) => s.tick === 0, 'listener startup')
    assert.equal(Object.keys(initial.world.people).length, 30)
    assert.equal(initial.running, false)
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } })
    const errors = []
    const posts = []
    const metricReads = []
    page.on('pageerror', (error) => errors.push(String(error)))
    page.on('request', (request) => { if (request.method() === 'POST') posts.push(request.url()) })
    // Registered before the first snapshot so every metric read is counted.
    page.on('request', (request) => {
      if (new URL(request.url()).pathname === '/api/v1/metrics') metricReads.push(request.method())
    })
    await page.goto(`${origin}/?mode=live`)
    // The activity panel lives on the People tab; the reset fields on Debug.
    await openTab(page, 'People')
    const activity = page.getByTestId('activity-panel')
    await activity.waitFor()
    await openTab(page, 'Debug')
    await page.getByRole('button', { name: /Runtime options/ }).click()
    assert.equal(await page.getByLabel('Reset laboratory kind').locator('option[value="daily_life"]').count(), 1)
    await eventually(() => page.getByLabel('Ticks (1–100)', { exact: true }).isEnabled(), Boolean, 'controls ready')
    await page.getByLabel('Ticks (1–100)', { exact: true }).fill('24')
    await page.getByRole('button', { name: '+N ticks', exact: true }).click()
    const stepped = await eventually(state, (s) => s.tick === 24, '24 real ticks')
    const receipts = stepped.world.receipts
    assert.ok(receipts.length >= 30, 'the scenario must record actual completed actions')
    await openTab(page, 'People')
    await eventually(() => activity.innerText(), (text) => text.includes(`${receipts.length} recorded completed settlement(s)`), 'full receipt count in browser')
    const byKind = {}
    for (const receipt of receipts) byKind[receipt.intent.kind] = (byKind[receipt.intent.kind] || 0) + 1
    assert.ok(byKind.work > 0, 'completed paid work must be represented')
    if (kind === 'daily_life') {
      assert.equal(stepped.scenario.id, 'laboratory-daily-life')
      for (const [id, person] of Object.entries(stepped.world.people)) {
        for (const need of ['satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing']) {
          assert.ok(person.needs[need] > 0, `${id}: ${need} is structurally unsatisfied`)
        }
      }
    }
    const cli = spawnSync(process.env.FDE_CLI || path.join(root, 'target/debug/fde-cli'), [
      'run', '--spatial', '--population', '30', '--seed', '1517', '--ticks', '24',
      '--laboratory-kind', kind,
    ], { encoding: 'utf8', timeout: 120000, maxBuffer: 32 * 1024 * 1024 })
    assert.equal(cli.status, 0, cli.stderr || String(cli.error || 'CLI failed'))
    assert.equal(JSON.parse(cli.stdout).state_hash, stepped.state_hash, 'daily-life CLI/server canonical hash parity')

    // D3: the Overview trends read the server's retained per-tick series, never a
    // series the browser accumulated, and a tick outside retention is named.
    const mutationsBeforeOverview = posts.length
    await openTab(page, 'Overview')
    const trends = page.locator('#panel-overview .trends')
    await trends.first().waitFor()
    await eventually(() => trends.innerText(), (text) => text.toLowerCase().includes('population per tick'), 'server metric trends')
    // The series starts at the first committed tick, so tick 0 is not retained.
    await eventually(() => page.locator('[data-role="overview-retention"]').innerText(),
      (text) => text.startsWith('Tick 0 is outside the server'), 'tick 0 outside retention')
    const hits = page.locator('#panel-overview .trends .spark__hit')
    await hits.last().hover()
    const tooltip = page.locator('#panel-overview .trends [data-role="spark-tooltip"]').first()
    await eventually(() => tooltip.innerText(),
      (text) => text.includes('tick 24 · Day 2 · 00:00'), 'per-point tooltip with tick and clock')
    assert.ok(metricReads.length > 0, 'the Overview reads /api/v1/metrics')
    assert.ok(metricReads.every((method) => method === 'GET'), 'metric reads are GET-only')
    assert.equal(posts.length, mutationsBeforeOverview, 'reading the metric series is read-only')

    // The activity panel lives on the People tab; return to it for its paging.
    await openTab(page, 'People')
    const beforeNavigation = (await state()).state_hash
    const mutationCount = posts.length
    await activity.getByRole('button', { name: 'Next page', exact: true }).click()
    await eventually(() => activity.innerText(), (text) => text.includes('Page 2 / 3'), 'person pagination')
    await openTab(page, 'Map')
    await page.getByRole('button', { name: 'Quadrant', exact: true }).click()
    await page.getByRole('button', { name: 'World map', exact: true }).click()
    assert.equal((await state()).state_hash, beforeNavigation)
    assert.equal(posts.length, mutationCount, 'pagination and map navigation are read-only')
    assert.deepEqual(errors, [])
    console.log(JSON.stringify({ status: 'PASS', kind, tick: 24, population: 30,
      completed: receipts.length, by_kind: byKind, activity_pagination: true,
      cli_hash_equal: true, navigation_mutations: posts.length - mutationCount,
      metric_reads: metricReads.length, overview_retention: true, spark_tooltip: true,
      page_errors: errors }))
  } catch (error) {
    console.error(stderr)
    throw error
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const code = await Promise.race([exited, delay(10000, undefined, { ref: false }).then(() => 'timeout')])
    if (code === 'timeout') { server.kill('SIGKILL'); await exited; throw new Error('Server shutdown timed out') }
    assert.equal(code, 0, `Server did not shut down cleanly: ${stderr}`)
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
