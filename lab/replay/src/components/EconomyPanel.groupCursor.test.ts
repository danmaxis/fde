import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import EconomyPanel from './EconomyPanel.vue'

/**
 * The per-group line under a filtered list. Inside the returned window it says
 * the group recorded no record at the cursor; when the cursor predates the
 * window the group is unknown, not empty.
 */
const world = {
  economy: {
    accounts: {
      '1': { id: 1, owner: { kind: 'organization', id: 1 }, balances: {}, location: null },
    },
    ledger: [
      { id: 7, tick: 3, movement: 'source', operation: 'production', cause: 'test', quantity: 1_000, resource: 1, from: null, to: 1 },
      { id: 8, tick: null, movement: 'source', operation: 'production', cause: 'test', quantity: 1_000, resource: 1, from: null, to: 1 },
    ],
    catalogue: {},
    contracts: {},
    reservations: {},
    shipments: [],
    recipes: {},
    contract_events: [],
  },
}

const NOTICE = 'Tick 0 is older than the returned event window (oldest 3)'

async function render(cursorNotice: string | null): Promise<string> {
  const app = createSSRApp({
    render: () => h(EconomyPanel, {
      world,
      events: [],
      quantityScale: 1_000,
      cursorTick: 0,
      onlyAtCursor: true,
      cursorNotice,
    }),
  })
  return renderToString(app)
}

describe('EconomyPanel per-group line at an unknown cursor', () => {
  it('words an empty group as unknown, not none, when the cursor predates the window', async () => {
    const html = await render(NOTICE)
    expect(html).toMatch(/<p class="unknown-note"[^>]*>The ledger entry at tick 0 is unknown, not none:/)
    expect(html).toContain('older than the returned event window')
    expect(html).not.toMatch(/No [^<]+ at tick 0; the filter hides/)
  })

  it('keeps the known-none wording inside the window', async () => {
    const html = await render(null)
    expect(html).toContain('No ledger entry at tick 0; the filter hides the other ticks.')
    expect(html).not.toContain('unknown, not none:')
  })
})
