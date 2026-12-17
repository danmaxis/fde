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

  it('words what happens inside a jail', async () => {
    const row = (act: string, more: Record<string, unknown> = {}) => ({ obligation: 5, debtor: 7, case: 'debt:5', act, tick: 30, ...more })
    const html = await render({
      world: { tick: 50, obligation_journal: { offences: [], obligations: [] } },
      events: [{ id: 3, tick: 30, kind: 'regime_recovery', inputs: { prosecuted: [
        row('got_away'), row('hurt_resisting'), row('contraband'), row('contraband_found'), row('tunnel_found'),
        row('tunnelled'), row('followed'), row('solitary'), row('riot'), row('worked', { wage: 400, paid: 200 }),
        row('work_refused'), row('paroled'), row('parole_denied'), row('parole_revoked', { rest: 9, why: 'new_case' }),
        row('parole_ended'), row('fight', { against: 9 }), row('guard_seized', { guard: 3 }),
        row('hostage_freed', { guard: 3, why: 'ransomed' }), row('hostage_freed', { guard: 4, why: 'let_go' }),
        row('hostage_freed', { guard: 5, why: 'recaptured' }), row('hostage_freed', { guard: 6, why: 'captor_dead' }),
        row('hostage_harmed', { guard: 3 }), row('hostage_killed', { guard: 3 }), row('ransom_asked', { guard: 3 }),
        row('hostage_escaped', { guard: 7 }), row('hostage_fought', { guard: 7, why: 'won' }), row('hostage_fought', { guard: 8, why: 'lost' }),
        row('treated_harder', { guard: 7 }), row('guard_left', { guard: 7 }), row('hostage_turned', { guard: 8 }),
        row('joined_gang'), row('gang_formed'), row('housed'), row('solitary_full'), row('work_idle'),
        row('bribe_brought'), row('bribed'), row('riot_damage'), row('places_wrecked'), row('records_burned'),
        row('riot_hurt'), row('riot_killed'), row('repaired'),
        row('held_back', { against: 9 }), row('recruited'), row('approach_reported'),
        row('contraband', { kind: 'weapon' }), row('fight', { against: 4, killed: true }),
        row('weapon_found'), row('weapon_taken', { against: 9 }), row('weapon_passed', { to: 6 }),
        row('riot_looted', { resource: 4, amount: 2000, by: 5 }), row('loot_found', { resource: 4, amount: 2000 }),
        row('recruiter_beaten', { by: 4, against: 9 }), row('recruiter_isolated', { against: 9, until: 60 }), row('work_unpaid'),
        row('trusted_again', { people: [4, 6] }),
        row('investigating', { by: 5, until: 28 }), row('investigated', { by: 5 }),
        row('investigating'), row('investigated'),
      ] } }],
    })
    for (const text of [
      'Found innocent: trusted again by those who know of it',
      'Person 5 took up the investigation, until tick 28', 'Person 5 finished the investigation',
      'The investigation was taken up', 'The investigation was finished',
      'Got hold of a weapon', 'Killed Person 4 in a fight', 'A search found their weapon',
      'Took the weapon of Person 9, whom they beat', 'Handed their weapon to Person 6',
      'The riot destroyed goods of the jail', 'Carried off 2.000 of the jail in the riot',
      'A search found 2.000 they carried off',
      'Beaten by Person 4 for approaching Person 9 of a rival organization',
      'Put in solitary until tick 60 for approaching Person 9 of a rival organization',
      'No work: the workshop cannot pay the wage',
      'Resisted and got away', 'Hurt resisting being taken', 'Got hold of a tool', 'A search found their tool',
      'A search found their tunnel', 'Got out through a tunnel', 'Followed somebody else out', 'Put in solitary',
      'Riot in the jail', 'Worked inside: 0.400 earned, 0.200 to the debt', 'Refused to work inside',
      'Released on parole', 'Parole denied', 'Parole revoked: 9 ticks left to serve', 'Parole ended',
      'Fought Person 9', 'Took guard Person 3 hostage breaking out', 'Let guard Person 3 go for a ransom',
      'Let guard Person 4 go', 'Guard Person 5 freed on their capture', 'Guard Person 6 freed: the captor is dead',
      'Hurt the hostage, guard Person 3', 'Killed the hostage, guard Person 3', 'A ransom was asked for guard Person 3',
      'Guard Person 7 got away from them', 'Guard Person 7 fought them and won', 'Guard Person 8 fought them and lost',
      'Treated harder by guard Person 7', 'Guard Person 7 left the service afterwards',
      'Joined a gang inside', 'Founded a gang inside with others', 'Given a block', 'Solitary is full: stays in the block',
      'No work: the workshop has nothing to work with', 'Was brought something to bribe with',
      'Bribed the officer searching', 'The riot destroyed goods of the jail', 'The riot wrecked places in the jail',
      "The riot burned the records of the court", 'Hurt in the riot', 'Killed in the riot',
      'A wrecked place of the jail was mended',
      'Held back from fighting Person 9', 'Taken into a rival organization in secret',
      'Reported a rival organization approaching them',
      'Sent guard Person 8 back to serve their organization in secret',
    ]) expect(html).toContain(text)
  })
  it('reports rows it could not read', async () => {
    const html = await render({ world: { tick: 3, obligation_journal: { obligations: [{ id: 'x' }], offences: [] } }, events: [] })
    expect(html).toContain('1 row could not be read')
  })
  it('shows court cases, who is at large, penalties and lost shipments', async () => {
    const html = await render({
      world: { tick: 50, obligation_journal: { offences: [], obligations: [
        { id: 1, terms: { kind: 'supply', debtor: 2, creditor: 1, resource: 1, principal: 2000, due_at: 33, cause: 'contract_penalty' },
          debtor_owner: organization(2), creditor_owner: organization(1), created_at: 30, status: 'open',
          principal_outstanding: 2000, interest_outstanding: 0 },
        { id: 2, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
          debtor_owner: person(8), creditor_owner: organization(2), created_at: 4, status: 'open',
          principal_outstanding: 12000, interest_outstanding: 0,
          servitude: { forced: true, employer: 2, since: 20, until: 44, order: 3, fled_at: 30 } },
      ] } },
      events: [
        { id: 3, tick: 20, kind: 'regime_recovery', inputs: {
          fled: [{ obligation: 2, debtor: 8, tick: 30 }],
          prosecuted: [
            { obligation: 4, debtor: 6, case: 'debt:4', act: 'unexecuted', tick: 20 },
            { obligation: 4, debtor: 6, case: 'debt:4', act: 'lapsed', tick: 24 },
            { obligation: 8, debtor: 11, case: 'debt:8', act: 'sentence_bent', tick: 20, person: 11, court: 3, for: 2, by: 4, term: 4, of: 8 },
            { obligation: 8, debtor: 11, case: 'debt:8', act: 'record_held', tick: 20, person: 11, court: 3, for: 2, by: 4, ticks: 8 },
            { obligation: 8, debtor: 11, case: 'debt:8', act: 'record_destroyed', tick: 20, person: 11, court: 3, for: 2, by: 4 },
            { obligation: 8, debtor: 11, case: 'debt:8', act: 'lapsed_unproven', tick: 24 },
            { obligation: 9, debtor: 12, case: 'debt:9', act: 'relieved', tick: 20, person: 12, court: 3, police: 4, for: 2, by: 5 },
            { obligation: 9, debtor: 12, case: 'debt:9', act: 'hidden', tick: 24, person: 12, court: 3, police: 4, for: 2, by: 5 },
            { obligation: 5, debtor: 7, case: 'debt:5', act: 'resisted', tick: 20 },
            { obligation: 5, debtor: 7, case: 'debt:5', act: 'misconduct', tick: 24 },
            { obligation: 5, debtor: 7, case: 'debt:5', act: 'escaped', tick: 28 },
            { obligation: 6, debtor: 9, case: 'debt:6', act: 'recaptured', tick: 28 },
            { obligation: 6, debtor: 9, case: 'debt:6', act: 'walked_free', tick: 32 },
            { obligation: 7, debtor: 10, case: 'debt:7', act: 'escape_failed', tick: 32 },
            { obligation: 5, debtor: 7, case: 'debt:5', act: 'guard_injured', tick: 28, guard: 3, by: 7, severity: 30 },
            { obligation: 5, debtor: 7, case: 'debt:5', act: 'guard_killed', tick: 28, guard: 4, by: 7 },
          ] } },
        { id: 6, tick: 12, kind: 'contract_shipment_lost', inputs: { shipment: 3, loss_ppm: 250000, draw: 1234 } },
      ],
    })
    for (const text of [
      'supply (penalty)', 'Court cases, as recorded', 'debt:4', 'Sentence stands: nobody will carry it out',
      'Lapsed: the records are gone and nobody is left who knows of it', 'Resisted being taken',
      'A shorter term was given: somebody in the court serves their organization',
      'The evidence was held back by somebody in the court who serves their organization',
      'The evidence was destroyed by somebody in the court who serves their organization',
      'Not brought to the court: somebody in the police serves their organization',
      'Not taken: somebody in the police serves their organization',
      'Lapsed: the evidence cannot be used',
      'Misconduct in custody', 'Escaped from custody', 'Brought back to custody',
      'Walked free: nobody is left to hold them', 'Fled the servitude',
      'Tried to escape and failed', 'Injured guard Person 3 breaking out', 'Killed guard Person 4 breaking out',
      'At large', 'Person 7 · escaped from custody at tick 28 · case debt:5',
      'Person 8 · fled servitude at tick 30 · debt 2',
      'Shipments lost on the way', 'Shipment 3 · lost at tick 12 · route loses 25% · draw 1234',
    ]) expect(html).toContain(text)
  })
})
