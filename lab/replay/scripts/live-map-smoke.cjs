/** Real loopback server/browser acceptance. No mocks of World or rendering. */
const assert = require('node:assert/strict')
const net = require('node:net')
const path = require('node:path')
const { spawn, spawnSync } = require('node:child_process')
const { setTimeout: delay } = require('node:timers/promises')
const { chromium } = require('playwright-core')
const { openTab } = require('./tab-nav.cjs')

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

async function main() {
  const root = path.resolve(__dirname, '../../..')
  const port = await freePort()
  const args = [
    '--port', String(port), '--seed', '42', '--population', '1',
    '--static-root', path.resolve(__dirname, '../dist'),
  ]
  if (process.env.FDE_TILED_MAP) args.push('--tiled-map', path.resolve(process.env.FDE_TILED_MAP))
  const server = spawn(process.env.FDE_SERVER || path.join(root, 'target/debug/fde-server'), args,
    { cwd: root, stdio: ['ignore', 'ignore', 'pipe'] })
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
  try {
    const initial = await eventually(state, (value) => value.tick === 0, 'listener startup')
    assert.equal(initial.world.movement.positions['1']?.known_at, 1, 'initial region must be a canonical host observation')
    browser = await chromium.launch({ headless: true,
      ...(process.env.FDE_CHROMIUM_EXECUTABLE ? { executablePath: process.env.FDE_CHROMIUM_EXECUTABLE } : {}) })
    page = await browser.newPage({ viewport: { width: 1280, height: 1000 } })
    const pageErrors = []
    const posts = []
    page.on('pageerror', (error) => pageErrors.push(String(error)))
    page.on('request', (request) => { if (request.method() === 'POST') posts.push(request.url()) })
    await page.goto(`${origin}/?mode=live`)
    // The live shell shows one tab at a time; the map lives on the Map tab.
    await openTab(page, 'Map')
    await page.waitForSelector('canvas', { timeout: 10000 })
    await page.getByRole('button', { name: 'Quadrant', exact: true }).click()
    await page.getByLabel('Map region').fill('2')
    await page.getByRole('button', { name: 'World map', exact: true }).click()
    assert.equal((await state()).state_hash, initial.state_hash)
    assert.equal(posts.length, 0, 'map navigation must not submit simulation commands')
    await eventually(async () => page.getByRole('button', { name: '+1 tick', exact: true }).isEnabled(), Boolean, 'controls ready')
    await page.getByRole('button', { name: '+1 tick', exact: true }).click()
    const stepped = await eventually(state, (value) => value.tick === 1, 'real World tick')
    assert.notEqual(stepped.state_hash, initial.state_hash)
    let cliHashEqual = null
    if (!process.env.FDE_TILED_MAP) {
      const cli = spawnSync(process.env.FDE_CLI || path.join(root, 'target/debug/fde-cli'),
        ['run', '--spatial', '--population', '1', '--seed', '42', '--ticks', '1'],
        { encoding: 'utf8', timeout: 15000 })
      assert.equal(cli.status, 0, cli.stderr)
      assert.equal(JSON.parse(cli.stdout).state_hash, stepped.state_hash, 'CLI/server canonical hash parity')
      cliHashEqual = true
    }
    // Reset moved into the Debug tab's Runtime menu; open it before using the fields.
    await openTab(page, 'Debug')
    await page.getByRole('button', { name: /Runtime options/ }).click()
    await eventually(async () => page.getByLabel('Reset population').isEnabled(), Boolean, 'reset controls ready')
    await page.getByLabel('Reset population').fill('101')
    await page.getByLabel('Reset seed (0–4294967295)').fill('77')
    await page.getByRole('button', { name: 'Reset…', exact: true }).click()
    await page.getByRole('button', { name: 'Confirm reset', exact: true }).click()
    const reset = await eventually(state, (value) => Object.keys(value.world.people).length === 101, 'population reset')
    assert.notEqual(reset.instance_id, stepped.instance_id)
    assert.equal(reset.tick, 0)
    if (process.env.FDE_TILED_MAP) assert.equal(reset.scenario.map.source, 'tiled-json.v1')
    else assert.equal(reset.world.movement.positions['101']?.known_at, 1)
    await eventually(async () => page.getByLabel('Reset population').isEnabled(), Boolean, 'post-reset client convergence')
    await openTab(page, 'Map')
    await page.waitForSelector('canvas')
    await page.waitForFunction(() => {
      const canvas = document.querySelector('canvas')
      const context = canvas?.getContext('2d')
      if (!context) return false
      const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data
      for (let index = 0; index < pixels.length; index += 4 * 37) {
        if (pixels[index] === 124 && pixels[index + 1] === 155 && pixels[index + 2] === 100) return true
      }
      return false
    })
    if (process.env.FDE_SCREENSHOT) await page.screenshot({ path: process.env.FDE_SCREENSHOT, fullPage: true })
    assert.deepEqual(pageErrors, [])
    console.log(JSON.stringify({ status: 'PASS', canvas: true, map_navigation_mutations: 0,
      tick_after_step: stepped.tick, reset_population: Object.keys(reset.world.people).length,
      reset_identity_rotated: true, cli_hash_equal: cliHashEqual, map_source: reset.scenario.map.source, page_errors: pageErrors }))
  } catch (error) {
    if (page) {
      console.error(JSON.stringify({ browser_failure: String(error),
        controls: await page.getByRole('region', { name: 'Live runtime controls' }).innerText().catch(() => 'unavailable'),
        alerts: await page.getByRole('alert').allTextContents().catch(() => []),
      }))
      if (process.env.FDE_SCREENSHOT) await page.screenshot({ path: `${process.env.FDE_SCREENSHOT}.failure.png`, fullPage: true }).catch(() => {})
    }
    throw error
  } finally {
    if (browser) await browser.close()
    if (server.exitCode === null && !launchError) server.kill('SIGTERM')
    const closed = await Promise.race([exited.then(() => true), delay(6000, undefined, { ref: false }).then(() => false)])
    if (!closed) { server.kill('SIGKILL'); await exited }
    if (errors && process.env.FDE_VERBOSE) process.stderr.write(errors)
  }
}

main().catch((error) => { console.error(error); process.exitCode = 1 })
