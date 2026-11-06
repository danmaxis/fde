import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ReplayTopBar from './ReplayTopBar.vue'
import type { ReplayDocument } from '../model/replay'
import type { FrameSelection } from '../model/projections'

const document: ReplayDocument = {
  schemaVersion: 1,
  title: 'Fuel, wages and institutional continuity',
  description: '',
  quantityScale: 1000,
  source: { scenario: 'world_production_wages_scenario', mode: 'scripted_replay', note: '' },
  labels: { accounts: {}, resources: {}, people: {}, organizations: {} },
  frames: [
    { id: 'f-0', title: 'Start', description: '', tick: 0, world: {}, assessment: { potential: 0, binding: [] }, evidence: { ledgerIds: [], receipts: [] } },
    { id: 'f-10', title: 'Tick ten', description: '', tick: 10, world: {}, assessment: { potential: 0, binding: [] }, evidence: { ledgerIds: [], receipts: [] } },
    { id: 'f-30', title: 'Tick thirty', description: '', tick: 30, world: {}, assessment: { potential: 0, binding: [] }, evidence: { ledgerIds: [], receipts: [] } },
  ],
}

const selection: FrameSelection = {
  frame: document.frames[1]!,
  position: 2,
  total: 3,
  isFirst: false,
  isLast: false,
}

async function render(): Promise<string> {
  return renderToString(createSSRApp({
    render: () => h(ReplayTopBar, { document, selection }),
  }))
}

describe('ReplayTopBar', () => {
  it('always shows the frame number and the recorded tick', async () => {
    const html = await render()
    expect(html).toContain('Tick')
    expect(html).toContain('Frame')
    expect(html).toContain('>2<')
    expect(html).toContain('/ 3')
    expect(html).toContain('>10<')
  })

  it('carries the slider and the play/step controls in the sticky bar', async () => {
    const html = await render()
    expect(html).toContain('type="range"')
    expect(html).toContain('Previous')
    expect(html).toContain('Next')
    expect(html).toContain('Replay')
    expect(html).toContain('Frame position')
  })

  it('keeps the read-only provenance visible', async () => {
    const html = await render()
    expect(html).toContain('SCRIPTED REPLAY')
    expect(html).toContain('recorded frame')
  })

  it('names the selected frame tick as the replay cursor', async () => {
    const html = await render()
    expect(html).toContain('Cursor: tick 10')
  })

  it('lists the playback shortcuts in the bar', async () => {
    const html = await render()
    for (const key of ['Space', 'period', 'comma', 'brackets']) {
      expect(html, `shortcut hint names ${key}`).toContain(key)
    }
  })

  it('says the recorded ticks carry no calendar instead of guessing a day', async () => {
    const html = await render()
    expect(html).toContain('data-role="calendar"')
    expect(html).toContain('calendar not recorded')
    expect(html).not.toContain('Day ')
  })
})
