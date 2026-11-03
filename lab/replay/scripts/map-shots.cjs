/**
 * Map tab screenshots for the round-2 worker report.
 *
 * Captures the Map tab at desktop and phone widths before any selection and
 * after selecting a person and a tile through the real rendered map geometry.
 * No mocks; the server is the built `fde-server` and the assets are `dist/`.
 *
 * Usage: node scripts/map-shots.cjs [--static-root DIR]
 * Output: /tmp/opencode/ux2-shots/*.png and map--metrics.json
 */
const fs = require('node:fs')
const net = require('node:net')
const path = require('node:path')
const { spawn } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')

const OUT = '/tmp/opencode/ux2-shots'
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

async function geometry(page) {
  const map = page.locator('.lab-map-canvas')
  await page.waitForFunction(() => document.querySelector('.lab-map-canvas')?.hasAttribute('data-map-geometry'))
  return JSON.parse(await map.getAttribute('data-map-geometry'))
}

async function clickWorld(page, worldX, worldY) {
  const geo = await geometry(page)
  const canvas = page.locator('canvas')
  await canvas.scrollIntoViewIfNeeded()
  const box = await canvas.boundingBox()
  if (!box) throw new Error('map canvas is not rendered')
  const gameX = (worldX - geo.worldView.x) * (geo.camera.width / geo.worldView.width)
  const gameY = (worldY - geo.worldView.y) * (geo.camera.height / geo.worldView.height)
  await page.mouse.click(box.x + gameX * (box.width / geo.game.width),
    box.y + gameY * (box.height / geo.game.height))
}

async function shot(page, viewport, state, fullPage) {
  const suffix = fullPage ? 'full' : 'fold'
  const file = path.join(OUT, `map--${viewport.name}--${state}--${suffix}.png`)
  await page.screenshot({ path: file, fullPage })
  return file
}

async function main() {
  const root = path.resolve(__dirname, '../../..')
  const staticRoot = path.resolve(process.env.FDE_STATIC_ROOT || path.resolve(__dirname, '../dist'))
  fs.mkdirSync(OUT, { recursive: true })
  const port = await freePort()
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'),
    ['--port', String(port), '--seed', '42', '--population', '30', '--static-root', staticRoot],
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
    const snapshot = await eventually(state, (value) => value.tick === 0, 'listener startup')
    const spawn = snapshot.scenario.map.spawns.find((entry) =>
      snapshot.world.movement.positions[String(entry.person)]?.known_at === entry.region)
    if (!spawn) throw new Error('no confirmed spawn to select')
    const tile = { x: (spawn.x + 10) % 32, y: (spawn.y + 10) % 32, region: spawn.region }
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })

    for (const viewport of VIEWPORTS) {
      const page = await browser.newPage({ viewport: { width: viewport.width, height: viewport.height } })
      const pageErrors = []
      page.on('pageerror', (error) => pageErrors.push(String(error)))
      await page.goto(`${origin}/?mode=live`)
      await page.getByRole('tab', { name: 'Map', exact: true }).click()
      await page.locator('#panel-map').waitFor({ state: 'visible', timeout: 15000 })
      await page.waitForSelector('canvas')
      await geometry(page)
      await delay(400)

      const capture = async (stateName) => {
        const metrics = await page.evaluate(() => ({
          scrollHeight: document.body.scrollHeight,
          scrollWidth: document.body.scrollWidth,
          innerWidth: window.innerWidth,
          hash: window.location.hash,
        }))
        records.push({
          viewport: viewport.name, state: stateName, ...metrics,
          horizontalOverflow: metrics.scrollWidth > metrics.innerWidth,
          files: [await shot(page, viewport, stateName, false), await shot(page, viewport, stateName, true)],
          pageErrors,
        })
      }

      await capture('before--no-selection')

      // Person: focus the quadrant, click the recorded spawn, then capture.
      await page.getByRole('button', { name: 'Quadrant', exact: true }).click()
      await page.getByLabel('Map region').fill(String(spawn.region))
      await eventually(() => geometry(page), (geo) => geo.mode === 'quadrant' && geo.region === spawn.region, 'spawn region')
      await clickWorld(page, spawn.x * 16 + 8, spawn.y * 16 + 8)
      await eventually(() => page.evaluate(() => location.hash), (hash) => hash.includes(`person=${spawn.person}`), 'person selected')
      await delay(400)
      await capture('after--person-selected')

      // Tile: clear, click a tile in the same quadrant, then capture.
      await page.keyboard.press('Escape')
      await eventually(() => page.evaluate(() => location.hash), (hash) => !hash.includes('person='), 'person cleared')
      await clickWorld(page, tile.x * 16 + 8, tile.y * 16 + 8)
      await eventually(() => page.evaluate(() => location.hash), (hash) => hash.includes(`tile=${tile.region}.${tile.x}.${tile.y}`), 'tile selected')
      await delay(400)
      await capture('after--tile-selected')
      await page.close()
    }
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(8000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (stderr && process.env.FDE_VERBOSE) process.stderr.write(stderr)
  }
  const file = path.join(OUT, 'map--metrics.json')
  fs.writeFileSync(file, JSON.stringify(records, null, 2))
  for (const record of records) {
    console.log(`${record.viewport.padEnd(9)} ${record.state.padEnd(24)} ` +
      `height=${String(record.scrollHeight).padEnd(6)} overflow=${record.horizontalOverflow ? 'yes' : 'none'} hash=${record.hash}`)
  }
  console.log(`metrics: ${file}`)
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
