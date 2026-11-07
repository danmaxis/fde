import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import LabTileMap from './LabTileMap.vue'
import { NO_SELECTION } from '../model/mapSelection'
import { parseTileWorld } from '../model/tileWorld'

/**
 * The map's keyboard shell is markup, so it is testable without Phaser: the
 * canvas region is focusable, its live region exists before any announcement,
 * and the visible controls that choose the arrow mode are present.
 */
const map = parseTileWorld({
  schema_version: 1, source: 'generated.v1', seed: 42,
  width: 2, height: 2, quadrant_size: 8,
  cells: ['plain', 'forest', 'river', 'urban'],
  facilities: [{ id: 'depot-1', kind: 'depot', region: 2, x: 3, y: 4 }],
  spawns: [{ person: 101, region: 2, x: 3, y: 4 }],
})

async function render(overrides: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(LabTileMap, {
      map,
      world: { people: {}, movement: { positions: {} } },
      selection: NO_SELECTION,
      focusRegion: null,
      ...overrides,
    }),
  })
  return renderToString(app)
}

describe('LabTileMap keyboard shell', () => {
  it('makes the canvas region focusable and described by its keyboard hint', async () => {
    const html = await render()
    const canvas = /<div[^>]*class="lab-map-canvas"[^>]*>/.exec(html)?.[0] ?? ''
    expect(canvas).toContain('tabindex="0"')
    expect(canvas).toContain('aria-describedby="tile-map-keyboard-hint"')
    expect(canvas).toContain('aria-keyshortcuts')
    expect(html).toContain('id="tile-map-keyboard-hint"')
  })

  it('has a live region, a visible arrow mode and a recentre control', async () => {
    const html = await render()
    expect(html).toContain('aria-live="polite"')
    expect(html).toContain('data-map-focus-status')
    expect(html).toContain('Recentre')
    expect(html).toContain('Arrow keys: pan')
  })
})

describe('local terrain notices', () => {
  it('says a replay records no local terrain instead of inventing one', async () => {
    const html = await render({ focusRegion: 1 })
    expect(html).toContain('local terrain not recorded in this replay')
    expect(html).toContain('data-local-map-status')
  })

  it('says local terrain is not loaded while no grid has arrived', async () => {
    const html = await render({
      focusRegion: 1,
      loadLocal: () => new Promise(() => { /* the read never settles in this shell test */ }),
    })
    expect(html).toContain('local terrain not loaded')
    expect(html).not.toContain('local terrain not recorded in this replay')
  })

  it('has no local notice in the world view', async () => {
    const html = await render()
    expect(html).not.toContain('data-local-map-status')
  })
})

describe('all-path drawing notice', () => {
  it('says every recorded path is drawn and the selected one keeps the thick line', async () => {
    const html = await render()
    expect(html).toContain('every person whose recorded path walks at least two tiles')
    expect(html).toContain('the selected person keeps the thicker line in the selection colour')
    expect(html).toContain('white on the dark theme, dark ink on the light theme')
    expect(html).not.toContain('white line')
    expect(html).not.toContain('A white ring')
  })
})

describe('local position notices', () => {
  it('says a replay records no local positions instead of inventing a tile', async () => {
    const html = await render({ focusRegion: 1 })
    expect(html).toContain('local positions not recorded in this replay')
    expect(html).toContain('data-local-positions-status')
  })

  it('says local positions are not loaded while no answer has arrived', async () => {
    const html = await render({
      focusRegion: 1,
      currentTick: 4,
      loadPositions: () => new Promise(() => { /* the read never settles in this shell test */ }),
    })
    expect(html).toContain('local positions not loaded')
    expect(html).not.toContain('local positions not recorded in this replay')
  })

  it('has no local position notice in the world view', async () => {
    const html = await render()
    expect(html).not.toContain('data-local-positions-status')
  })
})
