import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import HostControls from './HostControls.vue'
import type { HostCommandView } from '../model/hostCommands'

/** Server-rendered markup tests: the Vitest environment has no DOM. */
const view = (state: HostCommandView['state'], detail: string, extra: Partial<HostCommandView> = {}): HostCommandView => ({
  requestId: 'fde-r1', kind: 'inject', summary: 'resupply account 1 resource 3 +5000 scaled (host fuel resupply)',
  state, detail, reason: null, tick: null, ...extra,
})

async function render(props: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(HostControls, {
      canControl: true, tick: 9, quantityScale: 1_000,
      people: [{ id: 1, label: 'Person 1' }, { id: 2, label: 'Person 2' }],
      commands: [], error: null, ...props,
    }),
  })
  return renderToString(app)
}

describe('HostControls', () => {
  it('offers resupply, custody/release/death and a raw justice box', async () => {
    const html = await render()
    for (const text of ['Resupply account', 'Resupply resource', 'Resupply amount', 'Resupply cause', 'Queue resupply',
      'Queue custody', 'Queue release', 'Queue death', 'Justice input (JSON)', 'Queue justice input',
      'Route observation (JSON)', 'Queue route observation', 'Travel actor (ID)', 'Travel route ID',
      'Use observed route ID', 'Start travel',
      'Remote contract input (JSON)', 'Queue remote contract input'])
      expect(html).toContain(text)
    expect(html).toContain('Person 2')
  })

  it('offers a robbery and the collector stance as audited requests', async () => {
    const html = await render()
    for (const text of ['Robbery', 'Robber (person ID)', 'Account robbed (ID)', 'Robber&#39;s account (ID)',
      'Robbery resource', 'Robbery amount, at most', 'Queue robbery',
      'Collector of a private recovery profile', 'Recovery profile ID', 'Collector (person ID)',
      'Lender loses its credit records', 'Lender ID', 'Queue the loss',
      'Court loses its records', 'Court (organization ID)', 'Queue the court&#39;s loss',
      'Plant an agent', 'Agent (person ID)', 'Organization joined besides (ID)', 'Loyalty to it, 0 to 100',
      'In secret', 'Queue the plant',
      'Destroy a place', 'Location ID', 'Queue the destruction',
      'Leave voluntary servitude', 'Debt ID', 'Queue leaving', 'Queue flight',
      'Delay until tick', 'Queue carry out', 'Queue delay', 'Queue refusal'])
      expect(html).toContain(text)
  })

  it('shows an accepted command as queued and never as applied', async () => {
    const html = await render({ commands: [view('accepted', 'Queued, not yet applied')] })
    expect(html).toContain('data-state="accepted"')
    expect(html).toContain('Accepted — awaiting runtime audit')
    expect(html).toContain('Queued, not yet applied')
    expect(html).not.toContain('data-state="applied"')
    expect(html).not.toMatch(/Applied by runtime/)
  })

  it('shows the runtime audit outcome: applied and rejected are distinct', async () => {
    const applied = await render({ commands: [view('applied', 'Applied typed input', { tick: 10, reason: 'applied' })] })
    expect(applied).toContain('data-state="applied"')
    expect(applied).toContain('Applied by runtime at tick 10')
    const rejected = await render({ commands: [view('rejected', 'Rejected without domain mutation: unknown account',
      { tick: 10, reason: 'domain_rejected' })] })
    expect(rejected).toContain('data-state="rejected"')
    expect(rejected).toContain('Rejected by runtime at tick 10')
    expect(rejected).toContain('domain_rejected')
    expect(rejected).toContain('unknown account')
    expect(rejected).not.toContain('Applied by runtime')
  })

  it('renders the server refusal code and message', async () => {
    const html = await render({ error: 'RUNTIME_INVALID_SCENARIO: FDE-15 needs at least 5 people' })
    expect(html).toContain('RUNTIME_INVALID_SCENARIO: FDE-15 needs at least 5 people')
    expect(html).toContain('role="alert"')
  })

  it('disables every submit control while controls are unavailable', async () => {
    const html = await render({ canControl: false })
    expect(html.match(/<button[^>]*disabled/g)?.length).toBe(19)
  })

  it('keeps expert route and contract inputs clearly separated from accepted runtime outcomes', async () => {
    const html = await render({ commands: [view('accepted', 'Queued, not yet applied', { kind: 'contract', summary: 'contract create_remote' })] })
    expect(html).toContain('Route geometry, authority, costs, and evidence come from the host observer.')
    expect(html).toContain('Only create_remote and dispatch_period are requestable here; arrival and local settlement are scheduler-owned.')
    expect(html).toContain('data-state="accepted"')
    expect(html).not.toContain('Applied by runtime')
  })
})
