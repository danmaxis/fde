import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ReplayDebts from './ReplayDebts.vue'

/** Server-rendered markup tests: the Vitest environment has no DOM. */
const world = {
  tick: 40,
  justice: { cases: { 'debt:5': { subject: 7 } } },
  obligation_journal: {
    obligations: [
      { id: 1, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
        debtor_owner: { kind: 'person', id: 5 }, creditor_owner: { kind: 'organization', id: 2 },
        created_at: 4, status: 'open', principal_outstanding: 12000, interest_outstanding: 0 },
    ],
    offences: [],
  },
}

async function render(frame: Record<string, unknown>): Promise<string> {
  return renderToString(createSSRApp({ render: () => h(ReplayDebts, { frame: frame as never, quantityScale: 1_000 }) }))
}

describe('ReplayDebts', () => {
  it('shows the debts of the frame and who is at large by its saved state', async () => {
    const html = await render({ tick: 40, world, regimeState: { custody: { 'debt:5': { escaped_at: 28, escapes: 1 } } } })
    for (const text of [
      'Debts and recovery', 'Person 5', 'Organization 2', '12.000', '28 ticks late',
      'At large', 'Person 7 · escaped from custody at tick 28 · case debt:5',
      'no runtime event window',
    ]) expect(html).toContain(text)
    expect(html).not.toContain('saved no regime state')
  })

  it('says so where the file saved no regime state', async () => {
    const html = await render({ tick: 40, world })
    expect(html).toContain('Person 5')
    expect(html).toContain('saved no regime state')
  })
})
