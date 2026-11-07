import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import TuningTab from './TuningTab.vue'
import type { TuningMetadata } from '../model/live'

/**
 * The preset picker is a consumer of runtime metadata. It labels a laboratory
 * draft visibly, states its intent, and never queues anything until the
 * operator confirms the pending revision.
 */
const tuning: TuningMetadata = {
  schema_version: 1,
  revision: 2,
  parameters: [
    { name: 'needs.base_decay.satiety', group: 'needs.base_decay', type: 'integer',
      unit: 'need points per tick', min: 0, max: 100, value: 1, default: 1 },
    { name: 'needs.activity_decay.working.energy', group: 'needs.activity_decay', type: 'integer',
      unit: 'need points per tick', min: 0, max: 100, value: 0, default: 0 },
  ],
} as TuningMetadata

const withPresets = {
  ...tuning,
  presets: [
    {
      id: 'defaults', version: 1, title: 'Defaults', origin: 'built-in',
      description: 'Every tunable value back to the runtime default.',
      changes: {
        'needs.base_decay.satiety': 1,
        'needs.activity_decay.working.energy': 0,
      },
    },
    {
      id: 'demanding-work', version: 1, title: 'Demanding work', origin: 'laboratory-draft',
      description: 'Working burns energy faster than the passive baseline.',
      changes: { 'needs.activity_decay.working.energy': 4 },
    },
  ],
} as unknown as TuningMetadata

async function render(value: TuningMetadata = withPresets): Promise<string> {
  const app = createSSRApp({
    render: () => h(TuningTab, {
      canControl: true, tuning: value, commands: [], error: null,
    }),
  })
  return renderToString(app)
}

describe('TuningTab presets', () => {
  it('shows each preset with its title, origin chip and stated intent', async () => {
    const html = await render()
    expect(html).toContain('Defaults')
    expect(html).toContain('Built-in')
    expect(html).toContain('Demanding work')
    expect(html).toContain('Laboratory draft')
    expect(html).toContain('Working burns energy faster than the passive baseline.')
    expect(html).toContain('data-origin="laboratory-draft"')
  })

  it('applies no preset by itself: no pending revision before a choice is confirmed', async () => {
    const html = await render()
    expect(html).not.toContain('Pending revision')
    expect(html).toMatch(/<button[^>]*disabled[^>]*>\s*Queue tuning revision 3/)
  })

  it('marks the built-in defaults as the current choice without queueing it', async () => {
    const html = await render()
    expect(html).toMatch(/data-preset="defaults"[^>]*data-selected="true"/)
    expect(html).not.toMatch(/data-preset="demanding-work"[^>]*data-selected="true"/)
    expect(html).toMatch(/aria-pressed="true"[^>]*>\s*Defaults/)
  })

  it('keeps the existing grid when an older snapshot records no presets', async () => {
    const html = await render(tuning)
    expect(html).not.toContain('Laboratory draft')
    expect(html).toContain('Activity × need')
    expect(html).toContain('needs.base_decay.satiety')
  })
})
