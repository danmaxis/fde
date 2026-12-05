import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import RecoveryPanel from './RecoveryPanel.vue'

/** Server-rendered markup tests: the Vitest environment has no DOM. */
const person = (id: number) => ({ kind: 'person', id })
const organization = (id: number) => ({ kind: 'organization', id })
const world = {
  tick: 40,
  obligation_journal: {
    obligations: [
      { id: 1, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12,
        interest: { rate_ppm: 500000, period_ticks: 4 }, arrears: { compound: true } },
        debtor_owner: person(5), creditor_owner: organization(2), created_at: 4, status: 'open',
        principal_outstanding: 12000, interest_outstanding: 9000 },
    ],
    offences: [
      { sequence: 1, receipt: 6, tick: 16, offender: organization(2), hand: 3, victim: person(5), obligation: 1, resource: 1, taken: 1900 },
      { sequence: 2, receipt: 9, tick: 20, offender: organization(2), hand: 3, victim: person(5), obligation: 1, resource: 1, taken: 0,
        injury: { severity: 40, heals_at: 26 } },
    ],
  },
  robbery_journal: {
    receipts: [{ sequence: 1, tick: 19, victim: organization(2), taken: 250000, ledger_id: 90,
      input: { robber: 8, from: 2, to: 14, resource: 1, amount: 1000000 } }],
    restitutions: [{ sequence: 1, tick: 24, returned: 200000, input: { robbery: 1 } }],
  },
}
const events = [
  { id: 9, tick: 20, kind: 'regime_recovery', inputs: { lender: 'market-loans', profile: 'shark',
    withheld: { collector: 3, stance: 'refuse', debts: 5, turns: 2 }, dismissed: { collector: 3, replaced_by: 8 } } },
  { id: 11, tick: 24, kind: 'regime_recovery', inputs: { lender: 'market-loans', profile: 'shark', advance_ticks: 4 } },
]

async function render(props: { world: unknown; events: readonly unknown[] }): Promise<string> {
  return renderToString(createSSRApp({ render: () => h(RecoveryPanel, { quantityScale: 1_000, ...props }) }))
}

describe('RecoveryPanel', () => {
  it('shows debts, acts without authority, robberies and the collector record', async () => {
    const html = await render({ world, events })
    for (const text of [
      'Debts', 'Person 5', 'Organization 2', '12.000', '9.000', '28 ticks late', '50% compound',
      'Acts without legal authority', 'Taking', 'Injury', 'heals at tick 26', '1.900',
      'Robberies', 'Person 8', '250.000', '200.000', '50.000',
      'Collector', 'refuse', 'Dismissed, replaced by Person 8',
      'Lender under strain', 'market-loans', '4 ticks earlier',
    ]) expect(html).toContain(text)
  })

  it('says "not recorded" for a world without the journal and "none" for an empty one', async () => {
    const absent = await render({ world: { tick: 3 }, events: [] })
    expect(absent).toContain('This snapshot does not record debts')
    expect(absent).not.toContain('No debt on record')
    const empty = await render({ world: { tick: 3, obligation_journal: { obligations: [], offences: [] } }, events: [] })
    expect(empty).toContain('No debt on record')
    expect(empty).toContain('No act without legal authority on record')
    expect(empty).toContain('No robbery on record')
    expect(empty).not.toContain('This snapshot does not record debts')
  })

  it('reports rows it could not read', async () => {
    const html = await render({ world: { tick: 3, obligation_journal: { obligations: [{ id: 'x' }], offences: [] } }, events: [] })
    expect(html).toContain('1 row could not be read')
  })
})
