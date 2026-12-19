import { describe, expect, it } from 'vitest'

import { describeAllegianceAct, describeStanding, readAllegianceActs, readBeliefs, readStanding, type AllegianceActView } from './allegiance'

const events = [
  { id: 7, kind: 'regime_recovery', tick: 40, inputs: { prosecuted: [{ act: 'fight', tick: 40, debtor: 5, case: 'debt:1' }] } },
  { id: 8, kind: 'regime_allegiance', tick: 44, inputs: { acts: [
    { act: 'found_out', tick: 44, person: 5, organization: 6, main: 2, by: 9 },
    { act: 'beaten', tick: 44, person: 7, organization: 2, by: 3, for: 5 },
    { act: 'price_part', tick: 44, person: 5, organization: 2, to: 30, amount: 1500, obligation: 12 },
    { act: 'cooled', tick: 44, organization: 2, against: 6, by: 10 },
    { act: 'planted', tick: 44, person: 11, organization: 6, main: 2 },
    { act: 'something_new', tick: 44, person: 4, organization: 2 },
    { tick: 44, person: 4 },
  ] } },
]

describe('readAllegianceActs', () => {
  it('reads what the regime told of people of several organizations, and nothing else', () => {
    const view = readAllegianceActs(events)
    expect(view.acts.map((row) => row.act)).toEqual(['found_out', 'beaten', 'price_part', 'cooled', 'planted', 'something_new'])
    expect(view.acts[0]).toMatchObject({ eventId: 8, tick: 44, person: 5, organization: 6, main: 2, by: 9 })
    expect(view.acts[2]).toMatchObject({ to: 30, amount: 1500, obligation: 12 })
    // A row without an act cannot be read: counted, never filled in.
    expect(view.skipped).toBe(1)
    // Whether the file saved any such event at all.
    expect(view.recorded).toBe(true)
    expect(readAllegianceActs([events[0]]).recorded).toBe(false)
    expect(readAllegianceActs(undefined)).toEqual({ acts: [], skipped: 0, recorded: false })
  })

  it('says each act in words, and an act it does not know as recorded', () => {
    const name = (id: number | null) => id === null ? 'an organization' : `Organization ${id}`
    const amount = (scaled: number) => `${scaled / 1000}`
    const [found, beaten, part, cooled, planted, unknown] = readAllegianceActs(events).acts as [
      AllegianceActView, AllegianceActView, AllegianceActView, AllegianceActView, AllegianceActView, AllegianceActView,
    ]
    expect(describeAllegianceAct(found, name, amount)).toBe('Person 5 was found out by Person 9 as secretly of Organization 6')
    expect(describeAllegianceAct(beaten, name, amount)).toBe('Person 7 was beaten by Person 3 of Organization 2, for what Person 5 did')
    expect(describeAllegianceAct(part, name, amount)).toBe('Person 5 paid 1.5 of the price Organization 2 asks (debt 12)')
    expect(describeAllegianceAct(cooled, name, amount)).toBe('Organization 2 holds 10 less against Organization 6')
    expect(describeAllegianceAct(planted, name, amount)).toBe('Person 11 was sent by Organization 2 into Organization 6, and stays its member in secret')
    expect(describeAllegianceAct(unknown, name, amount)).toBe('something_new: Person 4, Organization 2')
  })
})

describe('breakaways and takeovers in words', () => {
  const name = (id: number | null) => id === null ? 'an organization' : `Organization ${id}`
  const amount = (scaled: number) => `${scaled}`
  const told = (acts: unknown[]) => readAllegianceActs([{ id: 1, tick: 20, kind: 'regime_allegiance', inputs: { acts } }]).acts
    .map((row) => describeAllegianceAct(row, name, amount))

  it('names who did it where the record does, and not where it does not', () => {
    expect(told([
      { act: 'expelled', tick: 8, person: 9, organization: 2, main: 1, by: 1 },
      { act: 'expelled', tick: 8, person: 9, organization: 2, main: 1 },
      { act: 'dropped', tick: 8, person: 9, organization: 2, main: 1, by: 3 },
      { act: 'dropped', tick: 8, person: 9, organization: 2, main: 1 },
      { act: 'office_captured', tick: 8, person: 8, organization: 1, office: 9, for: 2, by: 1 },
      { act: 'planted', tick: 8, person: 5, organization: 1, main: 2, by: 3 },
      { act: 'planted', tick: 8, person: 5, organization: 1, main: 2 },
    ])).toEqual([
      'Organization 1 expelled Person 9 for being of Organization 2, put out by Person 1',
      'Organization 1 expelled Person 9 for being of Organization 2',
      'Organization 2 dropped Person 9, by Person 3: found out, they are no use to it',
      'Organization 2 dropped Person 9: found out, they are no use to it',
      'Person 8 was put into a vacant office of Organization 1 (office 9) by Person 1, and is secretly of Organization 2',
      'Person 5 was sent by Organization 2 (by Person 3) into Organization 1, and stays its member in secret',
      'Person 5 was sent by Organization 2 into Organization 1, and stays its member in secret',
    ])
  })

  it('says who leads a founded organization and who put a leader out', () => {
    expect(told([
      { act: 'seat_opened', tick: 8, organization: 7, office: 12, name: 'lieutenant 1' },
      { act: 'seated', tick: 12, person: 5, organization: 7, office: 12, by: 4 },
      { act: 'seated', tick: 12, person: 5, organization: 7, office: 11, by: null },
      { act: 'leader_deposed', tick: 16, person: 4, by: 5, organization: 7, people: [5, 6], of: 2, held: true, weight: 200, support: 50 },
      { act: 'leader_deposed', tick: 16, person: 4, by: 5, organization: 7, people: [5], of: 2, held: false, weight: 100, support: 50 },
    ])).toEqual([
      'Organization 7 opened a seat: lieutenant 1 (office 12)',
      'Person 5 was seated in Organization 7 (office 12) by Person 4',
      'Person 5 was seated in Organization 7 (office 11)',
      'Person 5 and Person 6, 2 of the 2 lieutenants of Organization 7, put Person 4 out as leader, who was in custody; Person 5 leads now',
      'Person 5, 1 of the 2 lieutenants of Organization 7, put Person 4 out as leader; Person 5 leads now',
    ])
  })

  it('says who got somebody sent out, at whose word', () => {
    const row = { tick: 8, person: 6, organization: 7, main: 2, leader: 4 }
    expect(told([
      { ...row, act: 'extracted', by: 5 },
      { ...row, act: 'extracted', by: 4 },
      { ...row, act: 'extraction_failed', by: 5 },
      { ...row, act: 'extraction_failed', by: 4 },
    ])).toEqual([
      'Person 5 got Person 6 out of Organization 2 at the word of Person 4; they are openly of Organization 7 again',
      'Person 4 got Person 6 out of Organization 2; they are openly of Organization 7 again',
      'Person 5 tried to get Person 6 out of Organization 2 at the word of Person 4 and gave them away as of Organization 7',
      'Person 4 tried to get Person 6 out of Organization 2 and gave them away as of Organization 7',
    ])
  })

  it('says what an organization run for gain takes and shares', () => {
    const row = { tick: 8, organization: 7, leader: 4, resource: 1 }
    expect(told([
      { ...row, act: 'protection_taken', by: 5, amount: 300, people: [8, 9] },
      { ...row, act: 'gain_shared', amount: 30, people: [4, 5] },
      { act: 'leader_answers', tick: 8, person: 4, organization: 7, cause: 'earned', change: 6, over: null, people: [5] },
      { act: 'leader_answers', tick: 8, person: 4, organization: 7, cause: 'nothing', change: -4, over: null, people: [5] },
      { act: 'leader_answers', tick: 8, person: 4, organization: 7, cause: 'dominant', change: 3, over: null, people: [5] },
      { act: 'protection_reported', tick: 8, person: 5, organization: 7, by: 8 },
      { act: 'leader_answers', tick: 8, person: 4, organization: 7, cause: 'convicted', change: -15, over: 5, people: [5] },
    ])).toEqual([
      `Person 5 took ${amount(300)} of protection money for Organization 7, led by Person 4, from Person 8 and Person 9`,
      `Organization 7, led by Person 4, shared what came in: ${amount(30)} each to Person 4 and Person 5`,
      'Organization 7 trusts Person 4, who leads it, 6 more: they brought money in',
      'Organization 7 trusts Person 4, who leads it, 4 less: nothing came in',
      'Organization 7 trusts Person 4, who leads it, 3 more: it is stronger than those against it',
      'Person 8 told the court that Person 5 took protection money for Organization 7',
      'Organization 7 trusts Person 4, who leads it, 15 less: Person 5, whom they sent for money, was found guilty',
    ])
  })

  it('says who swayed a leader, how it turned out for them, and who backed a lieutenant', () => {
    expect(told([
      { act: 'planted', tick: 4, person: 6, organization: 2, main: 7, by: 4, swayed_by: 5 },
      { act: 'marked', tick: 4, person: 9, organization: 7, swayed_by: 5 },
      { act: 'adviser_answers', tick: 8, person: 5, organization: 7, leader: 4, cause: 'exposed', change: -20 },
      { act: 'adviser_answers', tick: 8, person: 5, organization: 7, leader: 4, cause: 'earned', change: 5 },
      { act: 'leader_deposed', tick: 8, person: 4, by: 5, organization: 7, people: [5], of: 2, held: false, weight: 100, support: 100, backed_by: [8, 9] },
    ])).toEqual([
      'Person 6 was sent by Organization 7 (by Person 4) into Organization 2, and stays its member in secret; Person 5 had the ear of its leader',
      'Organization 7 marked Person 9 for death; Person 5 had the ear of its leader',
      'Person 4, who leads Organization 7, trusts Person 5 20 less for the advice: somebody they sent was found out',
      'Person 4, who leads Organization 7, trusts Person 5 5 more for the advice: money came in',
      'Person 5, 1 of the 2 lieutenants of Organization 7, put Person 4 out as leader, backed by Person 8 and Person 9; Person 5 leads now',
    ])
  })

  it('says how a leader looks for whoever betrays him', () => {
    const row = { tick: 24, organization: 7, by: 4 }
    expect(told([
      { act: 'order_betrayed', tick: 8, person: 9, organization: 7, main: 2, by: 6, to: 3 },
      { ...row, act: 'suspected', over: 9, people: [5, 6], change: -30 },
      { ...row, act: 'tested', person: 5, seen: 40 },
      { ...row, act: 'cleared', person: 5 },
      { ...row, act: 'accused', person: 6, proven: true, rival: 2 },
      { ...row, act: 'accused', person: 5, proven: false, rival: null },
    ])).toEqual([
      'Person 6, who knew of it at the table of Organization 7, told Person 3 of Organization 2 that Person 9 was sent',
      'Person 4, who leads Organization 7, takes Person 5 and Person 6 to be 30 less loyal: they knew that Person 9 was sent',
      'Person 4, who leads Organization 7, tries Person 5 with an order only they know of',
      'Person 4, who leads Organization 7, cleared Person 5: the order did not come out',
      'Person 4, who leads Organization 7, accused Person 6, who had told Organization 2 of the order: they are found out',
      'Person 4, who leads Organization 7, accused Person 5, as the order came out; nothing could be shown of them',
    ])
  })

  it('says who is trusted again, and what the world bars about somebody', () => {
    const row = { act: 'barred', tick: 8, person: 5, by: null }
    expect(told([
      { act: 'suspicion_faded', tick: 8, person: 5, organization: 7, people: [4, 6], by: 10 },
      { act: 'suspicion_faded', tick: 8, person: 5, organization: null, people: [4], by: 10 },
      { ...row, what: 'kill', by: 9, why: 'regime:allegiance:mark' },
      { ...row, what: 'hurt', by: 9, why: 'regime:riot' },
      { ...row, what: 'arrest', why: 'detain' },
      { ...row, what: 'affiliation', why: 'regime:allegiance:expelled' },
      { ...row, what: 'office', why: 'regime:allegiance:coup' },
      { ...row, what: 'something_new' },
    ])).toEqual([
      'Person 4 and Person 6 take Person 5 of Organization 7 to be 10 more loyal: nothing new has shown',
      'Person 4 takes Person 5 to be 10 more loyal: nothing new has shown',
      'Person 5 is protected: Person 9 could not kill them',
      'Person 5 is protected: Person 9 could not hurt them',
      'Person 5 is protected: they could not be taken or held',
      'Person 5 is protected: what they belong to could not be changed',
      'Person 5 is protected: they could not be put out of their office',
      'Person 5 is protected: something_new was barred',
    ])
  })

  it('tells whom a leader is trying now', () => {
    const view = readStanding({ loyalty_tests: { 7: { of: 5, by: 4, since: 24 }, 8: { of: 5 } } })
    expect(view.rows.map((row) => describeStanding(row, (id) => `Organization ${id}`))).toEqual([
      'Person 4, who leads Organization 7, is trying Person 5 with an order only they know of since tick 24',
    ])
    expect(view.skipped).toBe(1)
    expect(view.unknown).not.toContain('loyalty_tests')
    expect(readStanding({}).unknown).toContain('loyalty_tests')
  })

  it('says what a leader answers for', () => {
    const row = { act: 'leader_answers', tick: 16, person: 4, organization: 7, over: 6, people: [5, 6] }
    expect(told([
      { ...row, cause: 'exposed', change: -10 },
      { ...row, cause: 'hurt', change: -5 },
      { ...row, cause: 'killed', change: -25 },
      { ...row, cause: 'succeeded', change: 8 },
      { ...row, cause: 'luck', change: 3, over: null },
      { act: 'leader_answers', tick: 16, person: 4, organization: 7, cause: 'exposed', over: 6 },
    ])).toEqual([
      'Organization 7 trusts Person 4, who leads it, 10 less: Person 6, whom they sent, was found out',
      'Organization 7 trusts Person 4, who leads it, 5 less: Person 6, whom they sent, was beaten for it',
      'Organization 7 trusts Person 4, who leads it, 25 less: Person 6, one of its own, was killed',
      'Organization 7 trusts Person 4, who leads it, 8 more: what they ordered over Person 6 was done',
      'Organization 7 trusts Person 4, who leads it, 3 more: luck',
      'Organization 7 trusts Person 4, who leads it, differently: Person 6, whom they sent, was found out',
    ])
  })

  it('says what moved somebody\'s loyalty and by how much', () => {
    expect(told([
      { act: 'loyalty_moved', tick: 8, person: 7, organization: 1, cause: 'away', by: -5, loyalty: 95 },
      { act: 'loyalty_moved', tick: 8, person: 7, organization: 1, cause: 'unpaid', by: -10, loyalty: 85 },
      { act: 'loyalty_moved', tick: 8, person: 7, organization: 1, cause: 'punished', by: -5, loyalty: 80 },
      { act: 'loyalty_moved', tick: 8, person: 7, organization: 1, cause: 'purged', by: -10, over: 9, loyalty: 70 },
      { act: 'loyalty_moved', tick: 8, person: 7, organization: 1, cause: 'later_cause', by: 3, loyalty: 73 },
      { act: 'office_captured', tick: 8, person: 8, organization: 1, office: 9, for: 2 },
      { act: 'loyalty_moved', tick: 8, person: 8, organization: 1, cause: 'promoted', by: 10, over: 8, loyalty: 50 },
      { act: 'loyalty_moved', tick: 8, person: 7, organization: 1, cause: 'passed_over', by: -5, over: 8, loyalty: 68 },
    ])).toEqual([
      'Person 7 feels 5 less for Organization 1 (now 95): no word from it for long',
      'Person 7 feels 10 less for Organization 1 (now 85): it owes them a wage past due',
      'Person 7 feels 5 less for Organization 1 (now 80): suspended from office',
      'Person 7 feels 10 less for Organization 1 (now 70): it expelled Person 9, who worked beside them',
      'Person 7 feels 3 more for Organization 1 (now 73): later_cause',
      'Person 8 was put into a vacant office of Organization 1 (office 9), and is secretly of Organization 2',
      'Person 8 feels 10 more for Organization 1 (now 50): put into an office',
      'Person 7 feels 5 less for Organization 1 (now 68): Person 8 was put into an office and they were not',
    ])
  })

  it('says who broke away, went over or came back, and who was won over', () => {
    expect(told([
      { act: 'broke_away', tick: 20, origin: 1, organization: 4, leader: 7, people: [7, 8, 9], place: 2, causes: { 7: ['low'], 8: ['low', 'away'], 9: ['grievance'] } },
      { act: 'broke_away', tick: 20, origin: 1, organization: 5, leader: 7, people: [7, 8], figure: 9, causes: { 7: ['figure'], 8: ['figure'] } },
      { act: 'defected_together', tick: 20, origin: 1, organization: 2, leader: 7, people: [7, 8], causes: { 7: ['suspected'], 8: ['suspected'] } },
      { act: 'breakaway_denied', tick: 20, origin: 1, mode: 'fixed', leader: 7, people: [7, 8], causes: { 7: ['suspected'], 8: ['suspected'] } },
      { act: 'inner_group_formed', tick: 20, origin: 1, group: 3, organization: 6, leader: 7, people: [7, 8], allowed_by: 2, causes: { 7: ['suspected'], 8: ['suspected'] } },
      { act: 'inner_group_denied', tick: 20, origin: 1, leader: 7, people: [7, 8], by: 2, causes: { 7: ['low'], 8: ['low'] } },
      { act: 'merged_back', tick: 28, origin: 1, organization: 4, people: [7, 8, 9], by: 1 },
      { act: 'recruited', tick: 4, person: 8, by: 7, organization: 2, main: 1 },
      { act: 'approach_refused', tick: 4, person: 8, by: 7, organization: 2, main: 1 },
      { act: 'recognized', tick: 4, person: 8, by: 7, organization: 2, main: 1 },
      { act: 'coup_attempted', tick: 4, organization: 1, for: 2, leader: 7, people: [7, 8], of: 6, support: 30 },
      { act: 'coup_succeeded', tick: 4, organization: 1, for: 2, deposed: [1], seated: [7] },
      { act: 'coup_succeeded', tick: 4, organization: 1, for: 2, deposed: [], seated: [] },
      { act: 'coup_failed', tick: 4, organization: 1, for: 2, people: [7, 8] },
      { act: 'coup_tried', tick: 4, person: 7, as: 'plotter', organization: 1, for: 2, court: 3 },
      { act: 'coup_tried', tick: 4, person: 1, as: 'deposed', organization: 1, for: 2, court: 3 },
      { act: 'coup_trial_bent', tick: 4, person: 7, organization: 1, for: 2, court: 3 },
      { act: 'merged_openly', tick: 12, organization: 1, into: 2, since: 4, people: [1, 7, 8], by: 7 },
      { act: 'merger_denied', tick: 12, organization: 1, into: 2, since: 4, reason: 'institution: merge precondition failed' },
      { act: 'leaked', tick: 8, organization: 1, for: 2, by: 7, resource: 1, amount: 10000, from_account: 1, to_account: 41 },
      { act: 'favoured', what: 'hire', tick: 9, organization: 1, for: 2, by: 7, account: 1, people: [11], passed_over: [3, 4] },
      { act: 'favoured', what: 'contract', tick: 12, organization: 1, for: 2, by: 7, lane: 'food-b', instead_of: 'food-a', resource: 2, quantity: 10000, price: 20000, other_quantity: 10000, other_price: 10000 },
      { act: 'relation_bent', tick: 8, organization: 1, toward: 3, for: 2, by: 7, was: 0, now: 15 },
      { act: 'relation_bent', tick: 8, organization: 1, toward: 3, for: 2, by: 7, was: 20, now: 5 },
    ])).toEqual([
      'Person 7, Person 8 and Person 9 broke away from Organization 1 and founded Organization 4, led by Person 7 (little loyalty left, no word from it for long, a wage owed)',
      'Person 7 and Person 8 broke away from Organization 1 and founded Organization 5, led by Person 7, following Person 9',
      'Person 7 and Person 8 left Organization 1 together for Organization 2 (taken for disloyal)',
      'Person 7 and Person 8 would have broken away from Organization 1, which lets none be founded out of it (taken for disloyal)',
      'Person 7 and Person 8 formed a group within Organization 1 (group 3), led by Person 7 and allowed by Person 2; in secret they are of Organization 6, its hidden side (taken for disloyal)',
      'Person 7 and Person 8 would have formed a group within Organization 1, led by Person 7: Person 2 did not allow it (little loyalty left)',
      'Person 7, Person 8 and Person 9 of Organization 4 came back to Organization 1, convinced by Person 1',
      'Person 8 of Organization 1 was won over by Person 7 and is secretly of Organization 2',
      'Person 8 of Organization 1 refused Person 7, and knows now that they are of Organization 2',
      'Person 7 tried to win over Person 8 of Organization 1: both were secretly of Organization 2 already, and know it of each other now',
      'Person 7 and Person 8, 2 of the 6 of Organization 1, tried to take it for Organization 2, led by Person 7',
      'The coup in Organization 1 won for Organization 2: Person 1 deposed, Person 7 seated',
      'The coup in Organization 1 won for Organization 2',
      'The coup in Organization 1 failed: Person 7 and Person 8 were put out of it',
      'Person 7 is to be tried by Organization 3 for the coup in Organization 1',
      'Person 1, deposed by the coup in Organization 1, is to be tried by Organization 3',
      'Person 7 is not tried for the coup in Organization 1: Organization 3 is with Organization 2',
      'Organization 1, controlled by Organization 2 since tick 4, was merged into it at the asking of Person 7: Person 1, Person 7 and Person 8 are of Organization 2 now',
      'Organization 1, controlled by Organization 2 since tick 4, was not merged into it (institution: merge precondition failed)',
      'Person 7 moved 10000 of what Organization 1 has to Organization 2, which controls it',
      'Person 7 gave work of Organization 1 to Person 11, of Organization 2, which controls it, over Person 3 and Person 4',
      'Person 7 had Organization 1 buy on food-b, the offer of Organization 2, which controls it, and not on food-a',
      'Person 7 made Organization 1 more hostile to Organization 3 (0 to 15), as Organization 2 is',
      'Person 7 made Organization 1 less hostile to Organization 3 (20 to 5), as Organization 2 is',
    ])
  })
})

const world = {
  tick: 60,
  institutions: { organizations: {
    2: { id: 2, name: 'Market', members: [] },
    6: { id: 6, name: 'Ring', members: [] },
    7: { id: 7, name: 'Crew', members: [] },
  } },
  people: {
    3: { id: 3, name: 'Person 3', life: 'alive', relations: { membership: 2, loyalty: 80 } },
    5: { id: 5, name: 'Person 5', life: 'alive', relations: { membership: 2, loyalty: 40, seen: { 3: 30 }, affiliations: [
      { organization: 6, since: 20, secret: true, loyalty: 90, known_to: { 9: 44 } },
      { organization: 7, since: 30, secret: false, loyalty: 10 },
      { organization: 8, since: 10, ended: 12, secret: true, loyalty: 50 },
    ] } },
    9: { id: 9, name: 'Person 9', life: 'alive', relations: { membership: null } },
    12: { id: 12, name: 'Person 12', life: { dead: { at: 50 } }, relations: { membership: 6 } },
  },
}

describe('readBeliefs', () => {
  it('shows what one person knows of the others: open memberships, and a secret one only if they found it out', () => {
    const three = readBeliefs(world, 3)
    expect(three.recorded).toBe(true)
    expect(three.observer).toMatchObject({ person: 3, alive: true })
    const five = three.rows.find((row) => row.person === 5)!
    expect(five.main).toBe(2)
    expect(five.known.map((row) => [row.organization, row.secret])).toEqual([[7, false]])
    // One membership under way that Person 3 does not know of; the ended one is no membership.
    expect(five.hidden.map((row) => row.organization)).toEqual([6])
    // What Person 3 makes of their loyalty, against what it is.
    expect(five.seenLoyalty).toBe(30)
    expect(five.seenMoved).toBe(true)
    expect(five.loyalty).toBe(40)

    const nine = readBeliefs(world, 9).rows.find((row) => row.person === 5)!
    expect(nine.known.map((row) => [row.organization, row.secret, row.since])).toEqual([[6, true, 44], [7, false, null]])
    expect(nine.hidden).toEqual([])
    // Nothing moved what Person 9 makes of their loyalty: the ordinary full, as core reads it.
    expect(nine.seenLoyalty).toBe(100)
    expect(nine.seenMoved).toBe(false)
  })

  it('leaves the observer out, keeps the dead, and tells an unknown observer or world apart from nothing known', () => {
    const view = readBeliefs(world, 3)
    expect(view.rows.map((row) => row.person)).toEqual([5, 9, 12])
    expect(view.rows.find((row) => row.person === 12)).toMatchObject({ alive: false, main: 6, loyalty: 100 })
    // Somebody who belongs nowhere has no loyalty to a main organization.
    expect(view.rows.find((row) => row.person === 9)).toMatchObject({ main: null, loyalty: null, seenLoyalty: null })
    expect(readBeliefs(world, 99)).toMatchObject({ recorded: true, observer: null, rows: [] })
    expect(readBeliefs({}, 3)).toMatchObject({ recorded: false, observer: null, rows: [] })
    // The dead know nothing any more: core counts only the living as knowing.
    const dead = readBeliefs(world, 12)
    expect(dead.observer).toMatchObject({ alive: false })
    expect(dead.rows.find((row) => row.person === 5)!.known).toEqual([])
  })
})

describe('readStanding', () => {
  const name = (id: number | null) => id === null ? 'an organization' : `Organization ${id}`
  const state = {
    breakaways: { 9: { origin: 2, tick: 40, leader: 5, causes: ['unpaid', 'purged'] }, 10: { origin: 2, tick: 44, leader: 7, causes: [], merged: 80 } },
    breakaway_denials: { 3: 52 },
    loyalty_tests: {},
    coups: { 3: { organization: 6, tick: 60, leader: 11, people: [11, 12], won: true }, 4: { organization: 6, tick: 64, leader: 13, people: [13], won: false } },
    holds: { 1: { by: 6, since: 20 }, 2: { by: 6, since: 24, merged: 72 }, 4: { by: 6, since: 28, denied: 'InvalidAuthority' }, 5: { since: 28 } },
    bent: { 'debt:3': { by: 4, for: 6, term: 2, destroyed: false }, 'debt:4': { by: 4, for: 6, held: 8, destroyed: false }, 'debt:5': { by: 4, for: 6, destroyed: true }, 'debt:6': { by: 4, for: 6, term: 3, held: 8, destroyed: false } },
  }

  it('reads what loyalty has done and still stands, in words', () => {
    const view = readStanding(state)
    expect(view.unknown).toEqual([])
    // A record that cannot be read is counted, never filled in.
    expect(view.skipped).toBe(1)
    expect(view.rows.map((row) => describeStanding(row, name))).toEqual([
      'Organization 1 is controlled from inside by Organization 6 since tick 20',
      'Organization 2 was controlled from inside by Organization 6 from tick 24 and merged into it at tick 72',
      'Organization 4 is controlled from inside by Organization 6 since tick 28; merging it was refused (InvalidAuthority)',
      'A coup for Organization 6 took Organization 3 at tick 60, led by Person 11 with Person 12',
      'A coup for Organization 6 failed in Organization 4 at tick 64, led by Person 13 alone',
      'Organization 9 was founded out of Organization 2 at tick 40, led by Person 5 (unpaid, purged)',
      'Organization 10 was founded out of Organization 2 at tick 44, led by Person 7, and merged back at tick 80',
      'Organization 3 denied a founding out of it at tick 52',
      'Case debt:3: Person 4 shortened the term to 2 ticks for Organization 6',
      'Case debt:4: Person 4 held the evidence back 8 ticks for Organization 6',
      'Case debt:5: Person 4 destroyed the record for Organization 6',
      'Case debt:6: Person 4 held the evidence back 8 ticks and shortened the term to 3 ticks for Organization 6',
    ])
  })

  it('keeps not known apart from nothing', () => {
    // No regime state at all, or one that is not an object: nothing is known.
    expect(readStanding(undefined)).toEqual({ rows: [], skipped: 0, unknown: ['holds', 'coups', 'breakaways', 'breakaway_denials', 'bent', 'loyalty_tests'] })
    expect(readStanding([1]).unknown).toHaveLength(6)
    // An older file gives some keys only: the others are not known.
    expect(readStanding({ holds: {}, coups: {} })).toEqual({ rows: [], skipped: 0, unknown: ['breakaways', 'breakaway_denials', 'bent', 'loyalty_tests'] })
    // Every key there and empty: known, and nothing.
    expect(readStanding({ holds: {}, coups: {}, breakaways: {}, breakaway_denials: {}, bent: {}, loyalty_tests: {} })).toEqual({ rows: [], skipped: 0, unknown: [] })
  })
})
