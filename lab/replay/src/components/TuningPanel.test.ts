import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import TuningPanel from './TuningPanel.vue'
import type { HostCommandView } from '../model/hostCommands'
import type { TuningMetadata } from '../model/live'

const tuning: TuningMetadata = {
  schema_version: 1,
  revision: 0,
  parameters: [
    { name: 'needs.base_decay.satiety', group: 'needs.base_decay', type: 'integer',
      unit: 'need points per tick', min: 0, max: 100, value: 1, default: 1 },
    { name: 'needs.activity_decay.working.satiety', group: 'needs.activity_decay', type: 'integer',
      unit: 'need points per tick', min: 0, max: 100, value: 0, default: 0 },
  ],
}

const view = (state: HostCommandView['state'], detail: string, extra: Partial<HostCommandView> = {}): HostCommandView => ({
  requestId: 'fde-t1', kind: 'tuning', summary: 'tuning needs.base_decay.satiety=2',
  state, detail, reason: null, tick: null, ...extra,
})

async function render(props: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(TuningPanel, {
      canControl: true, tuning, commands: [], error: null, ...props,
    }),
  })
  return renderToString(app)
}

describe('TuningPanel', () => {
  it('renders the runtime metadata, ranges and current revision', async () => {
    const html = await render()
    for (const text of ['needs.base_decay.satiety', 'needs.activity_decay.working.satiety',
      '0–100', 'need points per tick', 'revision 0', 'Queue tuning revision 1'])
      expect(html).toContain(text)
    expect(html).toContain('value="1"')
    expect(html).toContain('value="0"')
    expect(html).toContain('max="100"')
  })

  it('shows an accepted tuning change as queued and never as applied', async () => {
    const html = await render({ commands: [view('accepted', 'Queued, not yet applied')] })
    expect(html).toContain('data-state="accepted"')
    expect(html).toContain('Accepted — awaiting runtime audit')
    expect(html).not.toContain('data-state="applied"')
    expect(html).not.toMatch(/Applied by runtime/)
  })

  it('shows the runtime audit outcome: applied and rejected are distinct', async () => {
    const applied = await render({ commands: [view('applied', 'Applied typed input', { tick: 4, reason: 'applied' })] })
    expect(applied).toContain('data-state="applied"')
    expect(applied).toContain('Applied by runtime at tick 4')
    const rejected = await render({ commands: [view('rejected', 'Rejected without domain mutation', {
      tick: 4, reason: 'invalid_input' })] })
    expect(rejected).toContain('data-state="rejected"')
    expect(rejected).toContain('Rejected by runtime at tick 4')
    expect(rejected).toContain('invalid_input')
    expect(rejected).not.toContain('Applied by runtime')
  })

  it('renders the server refusal code and message', async () => {
    const html = await render({ error: 'TUNING_OUT_OF_RANGE: Tuning value is outside its advertised range' })
    expect(html).toContain('TUNING_OUT_OF_RANGE: Tuning value is outside its advertised range')
    expect(html).toContain('role="alert"')
  })

  it('disables submission and explains when metadata is unavailable', async () => {
    const missing = await render({ tuning: undefined })
    expect(missing).toContain('Tuning metadata is unavailable')
    expect(missing.match(/<button[^>]*disabled/g)?.length).toBe(1)
    const disabled = await render({ canControl: false })
    expect(disabled.match(/<button[^>]*disabled/g)?.length).toBe(1)
  })
})
