import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ReplayMapTab from './ReplayMapTab.vue'
import { parseReplayDocument, type ReplayDocument } from '../model/replay'
import { clone, createFixture, replayMapFixture } from '../model/testFixture'

function parse(raw: unknown): ReplayDocument {
  const parsed = parseReplayDocument(raw)
  if (!parsed.ok) throw new Error(`expected a valid replay document: ${parsed.errors.join('; ')}`)
  return parsed.document
}

/** The shipped export: a core-test replay with no laboratory map. */
function maplessReplay(): ReplayDocument {
  return parse(createFixture())
}

/**
 * A replay that records a map. The three fixture people sit on two spawn
 * regions: person 20 kept still (spawn region 2), person 21 moved to region 1
 * and person 40 kept still in region 1. Only the two whose canonical region is
 * still their spawn region may be drawn on a spawn tile.
 */
function mappedReplay(): ReplayDocument {
  const raw = clone(createFixture()) as Record<string, unknown>
  raw.map = replayMapFixture()
  const frames = raw.frames as Array<Record<string, unknown>>
  const world = frames[0]!.world as Record<string, unknown>
  world.movement = {
    journeys: {},
    current: {},
    positions: {
      '20': { known_at: 2 },
      '21': { known_at: 1 },
      '40': { known_at: 1 },
    },
  }
  return parse(raw)
}

async function render(overrides: Record<string, unknown> = {}): Promise<string> {
  const document = (overrides.document as ReplayDocument | undefined) ?? mappedReplay()
  return renderToString(createSSRApp({
    render: () => h(ReplayMapTab, {
      document,
      frame: document.frames[0]!,
      selectedPerson: null,
      selectedTile: null,
      ...overrides,
    }),
  }))
}

describe('ReplayMapTab', () => {
  it('says no map is recorded instead of drawing an empty canvas', async () => {
    const html = await render({ document: maplessReplay() })
    expect(html).toContain('no map recorded in this replay')
    expect(html).toContain('data-replay-map-status')
    expect(html).not.toContain('lab-map-canvas')
    expect(html).not.toContain('Laboratory tile maps')
  })

  it('renders the recorded map and places only people still in their spawn region', async () => {
    const html = await render()
    expect(html).toContain('Laboratory tile maps')
    expect(html).toContain('2×2 world · 8×8 quadrant · generated.v1')
    expect(html).toContain('3 confirmed regional positions')
    expect(html).toContain('3 recorded people')
    // Person 21 moved away from spawn region 2, so only 20 and 40 are placed.
    expect(html).toContain('The quadrant shows 2 local placements')
    expect(html).not.toContain('no map recorded in this replay')
  })

  it('keeps the replay terrain and position notes in a quadrant', async () => {
    const html = await render({ selectedTile: { region: 2, x: null, y: null } })
    expect(html).toContain('local terrain not recorded in this replay')
    expect(html).toContain('local positions not recorded in this replay')
    expect(html).not.toContain('local terrain not loaded')
    expect(html).not.toContain('local positions not loaded')
  })
})
