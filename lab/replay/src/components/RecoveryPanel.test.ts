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

  it('shows who is held now and what happened to debtors and hostages', async () => {
    const held = { tick: 40, obligation_journal: {
      obligations: [{ ...world.obligation_journal.obligations[0], hostages: [{ obligation: 1, person: 6, hand: 3, since: 20 }] }],
      offences: [{ sequence: 1, receipt: 4, tick: 26, offender: organization(2), hand: 3, victim: person(6), obligation: 1, resource: 1, taken: 0, bound_to: 9 }],
    } }
    const html = await render({ world: held, events: [
      { id: 4, tick: 20, kind: 'regime_recovery', inputs: { lender: 'l', profile: 'p',
        abducted: [{ obligation: 1, debtor: 5, hostage: 6, offence: 2, tick: 20 }],
        offered: [{ obligation: 1, debtor: 5, hostage: 6, employer: 3, terms: 'harsh', tick: 28 }],
        served: [{ obligation: 1, servant: 6, forced: false, held: 900, taken: 400, tick: 28 }] } },
      { id: 7, tick: 28, kind: 'regime_offences', inputs: { freed: [{ offence: 2, hostage: 6, obligation: 1, order: 9, tick: 28 }] } },
    ] })
    for (const text of [
      'Held now', 'Person 6', 'forced to work for account 9', 'since tick 20',
      'Servitude and hostages, as recorded', 'Taken hostage', 'Offered to work the debt off', 'harsh terms',
      'Paid from their work', '0.400', 'Freed by order 9',
    ]) expect(html).toContain(text)
    const none = await render({ world, events })
    expect(none).toContain('Nobody is held over an open debt.')
    expect(none).not.toContain('Servitude and hostages, as recorded')
  })

  it('shows refused orders with the executor appointed instead, or that none was', async () => {
    const world = { tick: 30, obligation_journal: { obligations: [], offences: [] } }
    const html = await render({ world, events: [
      { id: 4, tick: 20, kind: 'regime_recovery', inputs: { lender: 'bank', refused: [
        { obligation: 3, debtor: 10, order: 'servitude', refused_by: [5], executor: 2, tick: 20 },
        { obligation: 4, debtor: 11, order: 'garnish', refused_by: [5, 2], executor: null, tick: 20 },
      ] } },
    ] })
    for (const text of [
      'Orders an executor refused', 'servitude order against Person 10', 'refused by Organization 5',
      'carried out by Organization 2', 'refused by Organization 5, Organization 2', 'stands unexecuted',
    ]) expect(html).toContain(text)
    expect(await render({ world, events: [] })).not.toContain('Orders an executor refused')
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
