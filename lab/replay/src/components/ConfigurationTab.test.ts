import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ConfigurationTab from './ConfigurationTab.vue'
import type { HostCommandView } from '../model/hostCommands'
import type { LiveConfiguration } from '../model/live'
import { liveConfigurationFixture, undeclaredLiveConfigurationFixture } from '../model/testFixture'

const configuration = (): LiveConfiguration =>
  liveConfigurationFixture() as unknown as LiveConfiguration
const undeclared = (): LiveConfiguration =>
  undeclaredLiveConfigurationFixture() as unknown as LiveConfiguration

const command = (kind: HostCommandView['kind'], state: HostCommandView['state'],
  summary: string, extra: Partial<HostCommandView> = {}): HostCommandView => ({
  requestId: 'fde-config-1', kind, summary, state, detail: '', reason: null, tick: null, ...extra,
})

async function render(overrides: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(ConfigurationTab, {
      canControl: true,
      configuration: configuration(),
      commands: [],
      error: null,
      ...overrides,
    }),
  })
  return renderToString(app)
}

describe('ConfigurationTab', () => {
  it('renders one block per metadata section with parameters grouped by the runtime group', async () => {
    const html = await render()
    for (const id of ['travel', 'planner', 'prices'])
      expect(html).toContain(`data-section="${id}"`)
    for (const group of ['thresholds', 'cadence', 'orders', 'lane food', 'market court', 'market market'])
      expect(html).toContain(`data-group="${group}"`)
    expect(html.match(/data-parameter="/g)).toHaveLength(25)
  })

  it('renders an input by advertised type, with its unit, inclusive bounds and opening default', async () => {
    const html = await render()
    // integer → number input; quantity → exact decimal units; boolean → checkbox; choice → select
    expect(html).toContain('type="number"')
    expect(html).toContain('inputmode="decimal"')
    expect(html).toContain('type="checkbox"')
    expect(html).toContain('<select')
    expect(html).toContain('need points')
    expect(html).toContain('2–99')
    expect(html).toContain('default 30')
    expect(html).toContain('value="4.000"')
    expect(html).toContain('≥ 0.001')
    expect(html).toContain('essentials')
    expect(html).toContain('obligations')
    expect(html).toContain('replenishment')
    expect(html).toContain('aria-label="/urgency_threshold"')
    expect(html).toContain('aria-label="/lanes/0/tier"')
    expect(html).toContain('aria-label="/emergency_override"')
  })

  it('shows each section rule as plain text', async () => {
    const html = await render()
    expect(html).toContain('max_orders_per_org')
    expect(html).toContain('max_orders_per_run')
    expect(html).toContain('strictly rising below_periods')
  })

  it('shows each market multiplier and treats an absent market as 100 %', async () => {
    const html = await render()
    expect(html).toMatch(/data-market="court"[^>]*>\s*court[^<]*100 %/)
    expect(html).toMatch(/data-market="market"[^>]*>\s*market[^<]*300 %/)
    expect(html).toContain('current multiplier')
  })

  it('says an undeclared section was not declared and offers no inputs', async () => {
    const html = await render({ configuration: undeclared() })
    expect(html).toContain('data-declared="false"')
    expect(html).toContain('did not declare')
    expect(html).not.toContain('data-parameter')
    expect(html).not.toContain('<input')
  })

  it('starts with no pending diff and a disabled revision button', async () => {
    const html = await render()
    expect(html).not.toContain('Pending revision')
    expect(html).toContain('Queue revision 1')
    expect(html).toContain('Queue revision 2')
    expect(html).toContain('Queue revision 3')
    // Every section has Discard + Queue, both disabled while nothing is drafted.
    expect(html.match(/<button[^>]*disabled/g)).toHaveLength(6)
    expect(html).not.toContain('Applied by runtime')
  })

  it('disables every control when canControl is false', async () => {
    const html = await render({ canControl: false })
    expect(html.match(/<button[^>]*disabled/g)).toHaveLength(6)
    expect(html.match(/<input[^>]*disabled/g)?.length).toBe(24)
    expect(html.match(/<select[^>]*disabled/g)).toHaveLength(1)
  })

  it('reports accepted, applied and rejected revisions from the resolved audit trail only', async () => {
    const html = await render({
      commands: [
        command('set_planner', 'applied', 'planner revision 2', { tick: 10, detail: 'Applied typed input', reason: 'applied' }),
        command('set_prices', 'rejected', 'prices revision 3', { tick: 11, detail: 'Rejected without domain mutation', reason: 'domain_rejected' }),
        command('set_travel_policy', 'accepted', 'travel policy revision 1', { detail: 'Queued, not yet applied' }),
        command('inject', 'applied', 'resupply account 1 resource 3 +5000 scaled (host fuel resupply)'),
      ],
    })
    expect(html).toContain('Applied by runtime at tick 10')
    expect(html).toContain('Rejected by runtime at tick 11')
    expect(html).toContain('Accepted — awaiting runtime audit')
    expect(html).toContain('planner revision 2')
    expect(html).toContain('domain_rejected')
    expect(html).not.toContain('resupply account 1')
    expect(html).toContain('data-state="applied"')
    expect(html).toContain('data-state="rejected"')
    expect(html).toContain('data-state="accepted"')
  })

  it('states that configuration metadata is unavailable for an older snapshot', async () => {
    const html = await render({ configuration: undefined })
    expect(html).toContain('Configuration metadata is unavailable')
    expect(html).not.toContain('data-section')
    expect(html).not.toContain('<input')
  })

  it('renders the server refusal in an alert', async () => {
    const html = await render({ error: 'INVALID_CONTROL: unsupported payload kind' })
    expect(html).toContain('role="alert"')
    expect(html).toContain('INVALID_CONTROL: unsupported payload kind')
  })
})
