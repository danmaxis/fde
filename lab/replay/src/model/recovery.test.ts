import { describe, expect, it } from 'vitest'

import { readRecovery } from './recovery'

const person = (id: number) => ({ kind: 'person', id })
const organization = (id: number) => ({ kind: 'organization', id })

const world = {
  tick: 40,
  obligation_journal: {
    obligations: [
      { id: 1, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12,
        interest: { rate_ppm: 500000, period_ticks: 4 }, arrears: { compound: true }, cause: 'loan from market-loans' },
        debtor_owner: person(5), creditor_owner: organization(2), created_at: 4, status: 'open',
        principal_outstanding: 12000, interest_outstanding: 9000, periods_accrued: 7 },
      { id: 2, terms: { kind: 'wage', debtor: 2, creditor: 9, resource: 1, principal: 500, due_at: 60 },
        debtor_owner: organization(2), creditor_owner: person(7), created_at: 30, status: 'open',
        principal_outstanding: 500, interest_outstanding: 0 },
      { id: 3, terms: { kind: 'loan', debtor: 8, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
        debtor_owner: person(6), creditor_owner: organization(2), created_at: 4, status: 'settled',
        principal_outstanding: 0, interest_outstanding: 0 },
    ],
    offences: [
      { sequence: 1, receipt: 6, tick: 16, offender: organization(2), hand: 3, victim: person(5), obligation: 1, resource: 1, taken: 1900 },
      { sequence: 2, receipt: 9, tick: 20, offender: organization(2), hand: 3, victim: person(5), obligation: 1, resource: 1, taken: 0,
        injury: { severity: 40, heals_at: 26 } },
      { sequence: 3, receipt: 12, tick: 32, offender: organization(2), hand: 3, victim: person(5), obligation: 1, resource: 1, taken: 0,
        bound_to: 2 },
    ],
  },
  robbery_journal: {
    receipts: [
      { sequence: 1, tick: 19, victim: organization(2), taken: 250000, ledger_id: 90,
        input: { input_id: 'command:rob', observed_at: 19, source: 'host', proof: 'rob', robber: 8, from: 2, to: 14, resource: 1, amount: 1000000 } },
    ],
    restitutions: [
      { sequence: 1, tick: 24, returned: 200000, ledger_id: 99, authority_sequence: 0,
        input: { input_id: 'r1', observed_at: 24, source: 'regime', proof: 'r1', robbery: 1, executor: 3, order: 4, from: 14, amount: 250000, protected: 500 } },
    ],
  },
}

const events = [
  { id: 7, tick: 16, kind: 'regime_recovery', inputs: { lender: 'market-loans', profile: 'shark', private: true,
    withheld: { collector: 3, stance: 'refuse', debts: 5, turns: 1 } } },
  { id: 9, tick: 20, kind: 'regime_recovery', inputs: { lender: 'market-loans', profile: 'shark', private: true,
    withheld: { collector: 3, stance: 'refuse', debts: 5, turns: 2, no_successor: false },
    dismissed: { collector: 3, replaced_by: 8 } } },
  { id: 11, tick: 24, kind: 'regime_recovery', inputs: { lender: 'market-loans', profile: 'shark', private: true, advance_ticks: 4,
    garnished: [], injured: [], bonded: [] } },
  { id: 12, tick: 24, kind: 'command_applied', inputs: {} },
]

describe('readRecovery', () => {
  const view = readRecovery(world, events)

  it('lists every debt with what is owed and how late an open one is', () => {
    expect(view.recorded).toBe(true)
    expect(view.debts.map((debt) => [debt.id, debt.kind, debt.status, debt.lateTicks])).toEqual([
      [1, 'loan', 'open', 28], [2, 'wage', 'open', 0], [3, 'loan', 'settled', null],
    ])
    expect(view.debts[0]).toMatchObject({
      debtor: { kind: 'person', id: 5 }, creditor: { kind: 'organization', id: 2 }, resource: 1,
      principal: 12000, owedPrincipal: 12000, owedInterest: 9000, dueAt: 12, compound: true, ratePpm: 500000,
    })
    expect(view.debts[1]).toMatchObject({ compound: false, ratePpm: null })
  })

  it('shows the servitude a debt is worked off under, voluntary or by order', () => {
    const debt = (id: number, servitude?: unknown) => ({
      id, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
      debtor_owner: person(5), creditor_owner: organization(2), created_at: 4, status: 'open',
      principal_outstanding: 12000, interest_outstanding: 0, ...(servitude === undefined ? {} : { servitude }),
    })
    const view = readRecovery({ tick: 30, obligation_journal: { offences: [], obligations: [
      debt(1, { obligation: 1, forced: false, employer: 2, since: 16, until: 40 }),
      debt(2, { obligation: 2, forced: true, employer: 2, since: 20, until: 44, order: 6 }),
      debt(3),
      debt(4, { forced: 'yes' }),
    ] } }, [])
    expect(view.debts.map((row) => row.servitude)).toEqual([
      { forced: false, employer: 2, since: 16, until: 40, order: null, servant: null, unending: false, fledAt: null },
      { forced: true, employer: 2, since: 20, until: 44, order: 6, servant: null, unending: false, fledAt: null },
      null,
    ])
    expect(view.skipped).toBe(1)
    const hostage = readRecovery({ tick: 30, obligation_journal: { offences: [], obligations: [
      debt(1, { obligation: 1, forced: true, employer: 2, since: 24, until: 24, servant: 6, unending: true }),
    ] } }, [])
    expect(hostage.debts[0]?.servitude).toEqual(
      { forced: true, employer: 2, since: 24, until: 24, order: null, servant: 6, unending: true, fledAt: null })
  })

  it('names each act without legal authority by what it was', () => {
    expect(view.offences.map((offence) => [offence.sequence, offence.act, offence.tick, offence.hand])).toEqual([
      [1, 'taking', 16, 3], [2, 'injury', 20, 3], [3, 'bondage', 32, 3],
    ])
    expect(view.offences[0]?.taken).toBe(1900)
    expect(view.offences[1]?.healsAt).toBe(26)
    expect(view.offences[2]?.boundTo).toBe(2)
  })

  it('names a killing as a killing', () => {
    const killed = readRecovery({ tick: 9, obligation_journal: { obligations: [], offences: [
      { sequence: 1, receipt: 4, tick: 8, offender: organization(2), hand: 3, victim: person(6), obligation: 1, resource: 1, taken: 0, killed: true },
    ] } }, [])
    expect(killed.offences.map((offence) => offence.act)).toEqual(['killing'])
  })

  it('names the taking of a hostage and shows who is held over a debt', () => {
    const view = readRecovery({ tick: 30, obligation_journal: {
      obligations: [
        { id: 1, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
          debtor_owner: person(5), creditor_owner: organization(2), created_at: 4, status: 'open',
          principal_outstanding: 12000, interest_outstanding: 0,
          hostages: [{ obligation: 1, person: 6, hand: 3, since: 20 }] },
        { id: 2, terms: { kind: 'loan', debtor: 8, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
          debtor_owner: person(6), creditor_owner: organization(2), created_at: 4, status: 'open',
          principal_outstanding: 12000, interest_outstanding: 0 },
      ],
      offences: [
        { sequence: 1, receipt: 4, tick: 20, offender: organization(2), hand: 3, victim: person(6), obligation: 1, resource: 1, taken: 0, held: true },
      ],
    } }, [])
    expect(view.offences.map((offence) => offence.act)).toEqual(['hostage'])
    expect(view.debts.map((debt) => debt.hostages)).toEqual([[{ person: 6, hand: 3, since: 20 }], []])
  })

  it('says who is held now over an open debt and what they are made to do', () => {
    const loan = (id: number, debtor: number, status: string, extra: Record<string, unknown>) => ({
      id, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
      debtor_owner: person(debtor), creditor_owner: organization(2), created_at: 4, status,
      principal_outstanding: 12000, interest_outstanding: 0, ...extra })
    const view = readRecovery({ tick: 30, obligation_journal: {
      obligations: [
        loan(1, 5, 'open', { hostages: [{ obligation: 1, person: 6, hand: 3, since: 20 }] }),
        loan(2, 7, 'open', { hostages: [{ obligation: 2, person: 8, hand: 3, since: 20 }],
          servitude: { obligation: 2, forced: false, employer: 9, since: 24, until: 48, servant: 8 } }),
        loan(3, 9, 'open', { hostages: [{ obligation: 3, person: 10, hand: 3, since: 20 }] }),
        loan(4, 11, 'settled', { hostages: [{ obligation: 4, person: 12, hand: 3, since: 20 }] }),
      ],
      offences: [
        { sequence: 1, receipt: 4, tick: 26, offender: organization(2), hand: 3, victim: person(10), obligation: 3, resource: 1, taken: 0, bound_to: 9 },
      ],
    } }, [])
    expect(view.held).toEqual([
      { person: 6, debtor: 5, obligation: 1, since: 20, state: 'held', employer: null },
      { person: 8, debtor: 7, obligation: 2, since: 20, state: 'serving', employer: 9 },
      { person: 10, debtor: 9, obligation: 3, since: 20, state: 'forced', employer: 9 },
    ])
  })

  it('lists what happened to debtors and hostages from the recorded events', () => {
    const view = readRecovery({ tick: 30, obligation_journal: { obligations: [], offences: [] } }, [
      { id: 4, tick: 20, kind: 'regime_recovery', inputs: { lender: 'l', profile: 'p',
        abducted: [{ obligation: 1, debtor: 5, hostage: 6, offence: 2, tick: 20 }],
        indentured: [{ obligation: 7, debtor: 9, employer: 3, until: 44, tick: 20 }] } },
      { id: 6, tick: 28, kind: 'regime_recovery', inputs: { lender: 'l', profile: 'p',
        offered: [{ obligation: 1, debtor: 5, hostage: 6, employer: 3, terms: 'harsh', tick: 28 }],
        pressed: [{ obligation: 2, debtor: 7, hostage: 8, employer: 3, offence: 5, tick: 28 }],
        sentenced: [{ obligation: 3, debtor: 9, servant: 10, employer: 3, order: 2, until: 52, tick: 28 },
          { obligation: 4, debtor: 11, employer: 3, order: 3, until: 52, tick: 28 }],
        served: [{ obligation: 1, servant: 6, forced: false, held: 900, taken: 400, tick: 28 }, { obligation: 'x' }],
        discharged: [{ obligation: 4, debtor: 11, forced: true, written_off: 700, tick: 28 }],
        left: [{ obligation: 7, debtor: 9, paid: 900, tick: 28 }] } },
      { id: 7, tick: 28, kind: 'regime_offences', inputs: {
        freed: [{ offence: 2, hostage: 6, obligation: 1, order: 9, tick: 28 }] } },
    ])
    expect(view.custody.map((row) => [row.tick, row.what, row.obligation, row.person, row.hostage])).toEqual([
      [20, 'abducted', 1, 6, true], [20, 'indentured', 7, 9, false],
      [28, 'offered', 1, 6, true], [28, 'pressed', 2, 8, true],
      [28, 'sentenced', 3, 10, true], [28, 'sentenced', 4, 11, false],
      [28, 'served', 1, 6, true], [28, 'discharged', 4, 11, false], [28, 'left', 7, 9, false], [28, 'freed', 1, 6, true],
    ])
    // A term served with the debt still owed.
    const kept = readRecovery({ tick: 30, obligation_journal: { obligations: [], offences: [] } }, [
      { id: 8, tick: 28, kind: 'regime_recovery', inputs: {
        expired: [{ obligation: 4, debtor: 11, forced: true, owed: 700, tick: 28 }] } },
    ])
    expect(kept.custody.map((row) => [row.what, row.obligation, row.person, row.amount])).toEqual([['expired', 4, 11, 700]])
    expect(view.custody[2]).toMatchObject({ eventId: 6, terms: 'harsh', employer: 3 })
    expect(view.custody[4]).toMatchObject({ order: 2, until: 52 })
    expect(view.custody[6]).toMatchObject({ amount: 400 })
    expect(view.custody[7]).toMatchObject({ amount: 700 })
    expect(view.custody[8]).toMatchObject({ amount: 900 })
    expect(view.skipped).toBe(1)
  })

  it('lists a fugitive brought back with how long they were away', () => {
    const view = readRecovery({ tick: 30, obligation_journal: { obligations: [], offences: [] } }, [
      { id: 4, tick: 24, kind: 'regime_recovery', inputs: { lender: 'bank', recaptured: [
        { obligation: 3, debtor: 10, executor: 5, fled: 16, away: 8, until: 60, tick: 24 }] } },
    ])
    expect(view.custody).toEqual([expect.objectContaining({
      tick: 24, what: 'recaptured', obligation: 3, person: 10, hostage: false, until: 60, away: 8,
    })])
  })

  it('lists the orders an executor refused and who was appointed instead', () => {
    const view = readRecovery({ tick: 30, obligation_journal: { obligations: [], offences: [] } }, [
      { id: 4, tick: 20, kind: 'regime_recovery', inputs: { lender: 'bank', refused: [
        { obligation: 3, debtor: 10, order: 'servitude', refused_by: [5], executor: 2, tick: 20 },
        { obligation: 4, debtor: 11, order: 'garnish', refused_by: [5, 2], executor: null, tick: 20 },
        { obligation: 5, debtor: 12, order: 7, refused_by: [5], executor: null, tick: 20 },
      ] } },
    ])
    expect(view.refused).toEqual([
      { eventId: 4, tick: 20, obligation: 3, debtor: 10, order: 'servitude', refusedBy: [5], executor: 2 },
      { eventId: 4, tick: 20, obligation: 4, debtor: 11, order: 'garnish', refusedBy: [5, 2], executor: null },
    ])
    expect(view.skipped).toBe(1)
    expect(readRecovery({ tick: 1 }, []).refused).toEqual([])
  })

  it('lists an order passed over where an executor had nobody to carry it out', () => {
    const view = readRecovery({ tick: 30, obligation_journal: { obligations: [], offences: [] } }, [
      { id: 4, tick: 20, kind: 'regime_recovery', inputs: { lender: 'bank', refused: [
        { obligation: 3, debtor: 10, order: 'garnish', refused_by: [], nobody_at: [5], executor: 2, tick: 20 },
        { obligation: 4, debtor: 11, order: 'exile', refused_by: [5], nobody_at: [2], executor: null, tick: 20 },
        { obligation: 5, debtor: 12, order: 'garnish', refused_by: [], executor: null, tick: 20 },
        { obligation: 6, debtor: 13, order: 'garnish', refused_by: [], nobody_at: ['x'], executor: null, tick: 20 },
      ] } },
    ])
    expect(view.refused).toEqual([
      { eventId: 4, tick: 20, obligation: 3, debtor: 10, order: 'garnish', refusedBy: [], nobodyAt: [5], executor: 2 },
      { eventId: 4, tick: 20, obligation: 4, debtor: 11, order: 'exile', refusedBy: [5], nobodyAt: [2], executor: null },
    ])
    expect(view.skipped).toBe(2)
  })

  it('shows each robbery with what was returned and what is outstanding', () => {
    expect(view.robberies).toEqual([
      { sequence: 1, tick: 19, robber: 8, victim: { kind: 'organization', id: 2 }, from: 2, to: 14, resource: 1,
        taken: 250000, returned: 200000, outstanding: 50000 },
    ])
  })

  it('reads the collector record and lender strain from the recovery events', () => {
    expect(view.collector).toEqual([
      { eventId: 7, tick: 16, profile: 'shark', collector: 3, stance: 'refuse', debts: 5, turns: 1, replacedBy: null, noSuccessor: false },
      { eventId: 9, tick: 20, profile: 'shark', collector: 3, stance: 'refuse', debts: 5, turns: 2, replacedBy: 8, noSuccessor: false },
    ])
    expect(view.strain).toEqual([{ eventId: 11, tick: 24, lender: 'market-loans', advanceTicks: 4 }])
  })

  it('keeps "not recorded" apart from "recorded, none"', () => {
    const absent = readRecovery({ tick: 3 }, [])
    expect(absent.recorded).toBe(false)
    expect(absent.debts).toEqual([])
    const empty = readRecovery({ tick: 3, obligation_journal: { obligations: [], offences: [] } }, [])
    expect(empty.recorded).toBe(true)
    expect(readRecovery(null, null as never).recorded).toBe(false)
  })

  it('skips malformed rows instead of inventing values', () => {
    const odd = readRecovery({ tick: 5, obligation_journal: { obligations: [{ id: 'x' }, 7, null], offences: [{ sequence: 1 }] },
      robbery_journal: { receipts: [{ sequence: 1 }] } }, [{ kind: 'regime_recovery', inputs: { withheld: 3 } }])
    expect(odd.debts).toEqual([])
    expect(odd.offences).toEqual([])
    expect(odd.robberies).toEqual([])
    expect(odd.collector).toEqual([])
    expect(odd.skipped).toBe(5)
  })
  it('lists what a court did in each case, with the acts of a custody', () => {
    const court = readRecovery({ tick: 60, obligation_journal: { obligations: [], offences: [] } }, [
      { id: 3, tick: 20, kind: 'regime_recovery', inputs: { prosecuted: [
        { obligation: 4, debtor: 6, case: 'debt:4', act: 'convicted', tick: 20 },
        { obligation: 4, debtor: 6, case: 'debt:4', act: 'unexecuted', tick: 20 },
        { obligation: 5, debtor: 7, case: 'debt:5', act: 'resisted', tick: 20 },
      ], flight: [{ obligation: 2, debtor: 8, fled: 12, case: 'flight:2:12', act: 'detained', tick: 20 }] } },
      { id: 5, tick: 24, kind: 'regime_offences', inputs: { prosecuted: [
        { offence: 1, offender: 3, kind: 'offence', case: 'offence:1', act: 'misconduct', tick: 24 },
        { case: 'offence:2', act: 'opened' }, 7,
      ] } },
      { id: 8, tick: 28, kind: 'regime_recovery', inputs: { prosecuted: [
        { obligation: 4, debtor: 6, case: 'debt:4', act: 'lapsed', tick: 28 },
        { obligation: 5, debtor: 7, case: 'debt:5', act: 'detained', tick: 28 },
        { obligation: 5, debtor: 7, case: 'debt:5', act: 'escaped', tick: 28 },
      ] } },
    ])
    expect(court.cases.map((row) => `${row.tick} ${row.caseId} ${row.act} ${row.person} ${row.obligation}`)).toEqual([
      '20 debt:4 convicted 6 4', '20 debt:4 unexecuted 6 4', '20 debt:5 resisted 7 5', '20 flight:2:12 detained 8 2',
      '24 offence:1 misconduct 3 null', '28 debt:4 lapsed 6 4', '28 debt:5 detained 7 5', '28 debt:5 escaped 7 5',
    ])
    expect(court.cases[0]?.eventId).toBe(3)
    expect(court.skipped).toBe(2)
    // Out of custody and not brought back: at large.
    expect(court.atLarge).toEqual([{ person: 7, since: 28, from: 'custody', caseId: 'debt:5', obligation: 5 }])
  })

  it('lists flights from servitude and who is still at large', () => {
    const fled = readRecovery({ tick: 50, obligation_journal: { offences: [], obligations: [
      { id: 2, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
        debtor_owner: person(8), creditor_owner: organization(2), created_at: 4, status: 'open',
        principal_outstanding: 12000, interest_outstanding: 0,
        servitude: { forced: true, employer: 2, since: 20, until: 44, order: 3, fled_at: 30 } },
    ] } }, [
      { id: 4, tick: 30, kind: 'regime_recovery', inputs: { fled: [{ obligation: 2, debtor: 8, tick: 30, discipline: -50 }] } },
    ])
    expect(fled.debts[0]?.servitude?.fledAt).toBe(30)
    expect(fled.custody.map((row) => `${row.tick} ${row.what} ${row.person}`)).toEqual(['30 fled 8'])
    expect(fled.atLarge).toEqual([{ person: 8, since: 30, from: 'servitude', caseId: null, obligation: 2 }])
  })

  it('names a contract penalty and lists shipments lost on the way', () => {
    const supply = readRecovery({ tick: 50, obligation_journal: { offences: [], obligations: [
      { id: 1, terms: { kind: 'supply', debtor: 2, creditor: 1, resource: 1, principal: 2000, due_at: 33, cause: 'contract_penalty' },
        debtor_owner: organization(2), creditor_owner: organization(1), created_at: 30, status: 'open',
        principal_outstanding: 2000, interest_outstanding: 0 },
      { id: 2, terms: { kind: 'supply', debtor: 2, creditor: 1, resource: 1, principal: 5000, due_at: 33, cause: 'contract_failure_penalty' },
        debtor_owner: organization(2), creditor_owner: organization(1), created_at: 30, status: 'open',
        principal_outstanding: 5000, interest_outstanding: 0 },
    ] } }, [
      { id: 6, tick: 12, kind: 'contract_shipment_lost', inputs: { shipment: 3, loss_ppm: 250000, draw: 1234 } },
      { id: 7, tick: 13, kind: 'contract_shipment_arrived', inputs: { shipment: 4 } },
      { id: 8, tick: 14, kind: 'contract_shipment_lost', inputs: { loss_ppm: 250000 } },
    ])
    expect(supply.debts.map((row) => row.cause)).toEqual(['contract_penalty', 'contract_failure_penalty'])
    expect(view.debts[0]?.cause).toBe('loan from market-loans')
    expect(view.debts[1]?.cause).toBeNull()
    expect(supply.lostShipments).toEqual([{ eventId: 6, tick: 12, shipment: 3, lossPpm: 250000, draw: 1234 }])
    expect(supply.skipped).toBe(1)
  })
  it('reads who escaped custody from the saved custody state when the snapshot has it', () => {
    const world = { tick: 90, obligation_journal: { obligations: [], offences: [] },
      justice: { cases: { 'debt:5': { subject: 7 }, 'escape:debt:5:1': { subject: 7 }, 'offence:2': { subject: 3 } } } }
    // The escape happened before the event window: no event tells of it.
    const state = { custody: { 'debt:5': { escapes: 1 }, 'escape:debt:5:1': { escaped_at: 60, escapes: 1 },
      'offence:2': { escaped_at: 70, escapes: 1 }, 'debt:9': { escaped_at: 80 }, 'debt:8': 4 } }
    const view = readRecovery(world, [], state)
    expect(view.atLarge).toEqual([
      { person: 7, since: 60, from: 'custody', caseId: 'escape:debt:5:1', obligation: 5 },
      { person: 3, since: 70, from: 'custody', caseId: 'offence:2', obligation: null },
    ])
    // A case with no subject on record and an unreadable record are counted, not shown.
    expect(view.skipped).toBe(2)
    // Saved state wins over the events: somebody the events show as escaped is back.
    const back = readRecovery(world, [{ id: 3, tick: 20, kind: 'regime_recovery', inputs: { prosecuted: [
      { obligation: 5, debtor: 7, case: 'debt:5', act: 'escaped', tick: 20 }] } }], { custody: {} })
    expect(back.atLarge).toEqual([])
    // Without the state the events are all there is.
    const old = readRecovery(world, [{ id: 3, tick: 20, kind: 'regime_recovery', inputs: { prosecuted: [
      { obligation: 5, debtor: 7, case: 'debt:5', act: 'escaped', tick: 20 }] } }])
    expect(old.atLarge.map((row) => row.caseId)).toEqual(['debt:5'])
  })
})
