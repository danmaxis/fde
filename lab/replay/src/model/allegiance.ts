/**
 * Read-only projection of people who belong to several organizations.
 *
 * What the regime told of them comes from the recorded `regime_allegiance`
 * events; who knows what of whom comes from the serialized `World`, read as
 * core reads it: an open membership is known to everybody, a secret one to
 * whoever found it out, and only the living know anything. Nothing is decided
 * here: a row that cannot be read is counted as skipped, never filled in, and
 * a world without people is "not recorded", which is not "nothing known".
 */

export interface AllegianceActView {
  readonly eventId: number | null
  readonly tick: number
  readonly act: string
  readonly person: number | null
  readonly organization: number | null
  /** The main organization of `person` when it happened, or the sender of somebody planted. */
  readonly main: number | null
  readonly by: number | null
  readonly victim: number | null
  /** Whose act somebody else is beaten for; for an office taken, the organization it was taken for. */
  readonly for: number | null
  readonly office: number | null
  readonly to: number | null
  readonly against: number | null
  readonly amount: number | null
  readonly obligation: number | null
  /** The organization a group left. */
  readonly origin: number | null
  readonly people: readonly number[]
  readonly leader: number | null
  readonly figure: number | null
  /** Why a loyalty moved, and the causes of those who left together, each once. */
  readonly cause: string | null
  readonly causes: readonly string[]
  /** By how much a loyalty, or the trust in a leader, moved, signed, and what a loyalty is after. */
  readonly change: number | null
  readonly loyalty: number | null
  readonly over: number | null
  /** After a coup: who was put out of office, who took the seats, how many the organization had, who tries, and as what. */
  readonly deposed: readonly number[]
  readonly seated: readonly number[]
  readonly of: number | null
  readonly court: number | null
  readonly as: string | null
  /** A merger: into which organization, controlled since which tick, and why it was refused. */
  readonly into: number | null
  readonly since: number | null
  readonly reason: string | null
  /** A relation bent: toward which organization, and its hostility before and after. */
  readonly toward: number | null
  readonly was: number | null
  readonly now: number | null
  /** A seat opened: what it is called. A leader put out: whether they were in custody. */
  readonly name: string | null
  readonly held: boolean | null
  /** Who had the leader's ear when it was decided, and the members behind a lieutenant. */
  readonly swayedBy: number | null
  readonly backedBy: readonly number[]
  /** Of somebody accused: whether it could be shown, and whose they are. */
  readonly proven: boolean | null
  readonly rival: number | null
  /** Of something the world bars about a protected person, or of a favour: what. */
  readonly what: string | null
  /** Who went without for a favour, and the offer taken and the one left. */
  readonly passedOver: readonly number[]
  readonly lane: string | null
  readonly insteadOf: string | null
  /** A group within: its number, and who allowed it. */
  readonly group: number | null
  readonly allowedBy: number | null
}

export interface AllegianceActs {
  readonly acts: readonly AllegianceActView[]
  readonly skipped: number
  /** Whether any `regime_allegiance` event was saved at all. */
  readonly recorded: boolean
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === 'object' && value !== null && !Array.isArray(value) ? value as Record<string, unknown> : null
}
function list(value: unknown): unknown[] { return Array.isArray(value) ? value : [] }
function count(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 ? value : null
}
function signed(value: unknown): number | null {
  return typeof value === 'number' && Number.isSafeInteger(value) ? value : null
}

export function readAllegianceActs(events: readonly unknown[] | null | undefined): AllegianceActs {
  const acts: AllegianceActView[] = []
  let skipped = 0
  let recorded = false
  for (const value of Array.isArray(events) ? events : []) {
    const event = record(value)
    const inputs = record(event?.inputs)
    const at = count(event?.tick)
    if (event === null || event.kind !== 'regime_allegiance' || inputs === null || at === null) continue
    recorded = true
    for (const entry of list(inputs.acts)) {
      const row = record(entry)
      if (row === null || typeof row.act !== 'string') { skipped += 1; continue }
      acts.push({
        eventId: count(event.id), tick: count(row.tick) ?? at, act: row.act, person: count(row.person),
        organization: count(row.organization), main: count(row.main), by: count(row.by), victim: count(row.victim),
        for: count(row.for), office: count(row.office), to: count(row.to), against: count(row.against), amount: count(row.amount),
        obligation: count(row.obligation), origin: count(row.origin),
        people: list(row.people).map(count).filter((id): id is number => id !== null),
        leader: count(row.leader), figure: count(row.figure),
        cause: typeof row.cause === 'string' ? row.cause : null,
        causes: causesOf(row.causes),
        change: signed(row.act === 'loyalty_moved' ? row.by : row.change),
        loyalty: count(row.loyalty), over: count(row.over),
        deposed: list(row.deposed).map(count).filter((id): id is number => id !== null),
        seated: list(row.seated).map(count).filter((id): id is number => id !== null),
        of: count(row.of), court: count(row.court), as: typeof row.as === 'string' ? row.as : null,
        into: count(row.into), since: count(row.since), reason: typeof row.reason === 'string' ? row.reason : null,
        toward: count(row.toward), was: count(row.was), now: count(row.now),
        name: typeof row.name === 'string' ? row.name : null,
        held: typeof row.held === 'boolean' ? row.held : null,
        swayedBy: count(row.swayed_by),
        backedBy: list(row.backed_by).map(count).filter((id): id is number => id !== null),
        proven: typeof row.proven === 'boolean' ? row.proven : null,
        rival: count(row.rival),
        what: typeof row.what === 'string' ? row.what : null,
        passedOver: list(row.passed_over).map(count).filter((id): id is number => id !== null),
        lane: typeof row.lane === 'string' ? row.lane : null,
        insteadOf: typeof row.instead_of === 'string' ? row.instead_of : null,
        group: count(row.group), allowedBy: count(row.allowed_by),
      })
    }
  }
  return { acts, skipped, recorded }
}

const someone = (id: number | null) => id === null ? 'Somebody' : `Person ${id}`

/** The causes of a group, each once, in the order the regime checks them. */
const CAUSES = ['low', 'away', 'grievance', 'suspected', 'purged', 'figure']
function causesOf(value: unknown): string[] {
  const seen = new Set<string>()
  for (const entry of Object.values(record(value) ?? {})) {
    for (const cause of list(entry)) if (typeof cause === 'string') seen.add(cause)
  }
  return [...seen].sort((a, b) => {
    const [x, y] = [CAUSES.indexOf(a), CAUSES.indexOf(b)]
    return (x < 0 ? CAUSES.length : x) - (y < 0 ? CAUSES.length : y) || a.localeCompare(b)
  })
}
const CAUSE_WORDS: Record<string, string> = {
  low: 'little loyalty left', away: 'no word from it for long', grievance: 'a wage owed',
  suspected: 'taken for disloyal', purged: 'expelled together',
}
const MOVED_WORDS: Record<string, string> = {
  away: 'no word from it for long', unpaid: 'it owes them a wage past due', punished: 'suspended from office',
  promoted: 'put into an office',
}
function together(people: readonly number[]): string {
  const names = people.map((id) => `Person ${id}`)
  if (names.length === 0) return 'Some people'
  if (names.length === 1) return names[0]!
  return `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`
}
function why(row: AllegianceActView): string {
  const words = row.causes.filter((cause) => cause !== 'figure').map((cause) => CAUSE_WORDS[cause] ?? cause)
  return words.length === 0 ? '' : ` (${words.join(', ')})`
}

/**
 * The recorded act in words. `name` says an organization, `amount` a scaled
 * quantity. An act this view does not know is shown as recorded.
 */
export function describeAllegianceAct(
  row: AllegianceActView,
  name: (organization: number | null) => string,
  amount: (scaled: number) => string,
): string {
  const told = describeAct(row, name, amount)
  return row.swayedBy === null ? told : `${told}; ${someone(row.swayedBy)} had the ear of its leader`
}

const ADVICE_WORDS: Record<string, string> = {
  exposed: 'somebody they sent was found out', hurt: 'somebody they sent was beaten for it',
  killed: 'one of their own was killed', succeeded: 'it was done',
  earned: 'money came in', nothing: 'nothing came in',
}

function barred(row: AllegianceActView): string {
  const does = (verb: string) => row.by === null ? `nobody could ${verb} them` : `${someone(row.by)} could not ${verb} them`
  switch (row.what) {
    case 'kill': return does('kill')
    case 'hurt': return does('hurt')
    case 'arrest': return row.by === null ? 'they could not be taken or held' : does('take or hold')
    case 'affiliation': return 'what they belong to could not be changed'
    case 'office': return 'they could not be put out of their office'
    default: return `${row.what ?? 'what was tried'} was barred`
  }
}

function describeAct(
  row: AllegianceActView,
  name: (organization: number | null) => string,
  amount: (scaled: number) => string,
): string {
  const who = someone(row.person)
  const of = name(row.organization)
  const by = someone(row.by).replace('Somebody', 'somebody')
  switch (row.act) {
    case 'found_out': return `${who} was found out by ${by} as secretly of ${of}`
    case 'reported': return `${by.replace('somebody', 'Somebody')} told ${name(row.main)} that ${who} is secretly of ${of}: it is no secret any more`
    case 'silenced': return `${who}, secretly of ${of}, killed ${someone(row.victim).replace('Somebody', 'somebody')}, who knew`
    case 'expelled': return `${name(row.main)} expelled ${who} for being of ${of}${row.by === null ? '' : `, put out by ${someone(row.by)}`}`
    case 'distrusted': return `${who} is trusted less in ${name(row.main)} for being of ${of}`
    case 'dropped': return `${of} dropped ${who}${row.by === null ? '' : `, by ${someone(row.by)}`}: found out, they are no use to it`
    case 'retaliated': return `${by.replace('somebody', 'Somebody')} of ${of} attacked ${someone(row.victim).replace('Somebody', 'somebody')} for what was done to ${who}`
    case 'silenced_by_own': return `${who} was killed by ${by} of ${of} before they could talk`
    case 'defected': return `${who} left ${name(row.main)} for ${of}`
    case 'quit': return `${who} left ${of}`
    case 'beaten': return row.for === null
      ? `${who} was beaten by ${by} of ${of}`
      : `${who} was beaten by ${by} of ${of}, for what ${someone(row.for)} did`
    case 'marked': return `${of} marked ${who} for death`
    case 'mark_killed': return `${who}, marked by ${of}, was killed by ${by}`
    case 'price_part': return `${who} paid ${row.amount === null ? 'part' : amount(row.amount)} of the price ${of} asks${row.obligation === null ? '' : ` (debt ${row.obligation})`}`
    case 'price_paid': return `${who} paid ${row.amount === null ? 'the rest' : amount(row.amount)} and owes ${of} nothing more${row.obligation === null ? '' : ` (debt ${row.obligation})`}`
    case 'price_unpaid': return `${who} did not pay the price ${of} asked in time`
    case 'planted': return `${who} was sent by ${name(row.main)}${row.by === null ? '' : ` (by ${someone(row.by)})`} into ${of}, and stays its member in secret`
    case 'cooled': return `${of} holds ${row.by ?? 'somewhat'} less against ${name(row.against)}`
    case 'loyalty_moved': {
      const moved = row.change === null ? 'differently' : `${Math.abs(row.change)} ${row.change < 0 ? 'less' : 'more'}`
      const now = row.loyalty === null ? '' : ` (now ${row.loyalty})`
      const cause = row.cause === 'purged'
        ? `it expelled ${someone(row.over).replace('Somebody', 'somebody')}, who worked beside them`
        : row.cause === 'passed_over'
          ? `${someone(row.over)} was put into an office and they were not`
        : row.cause === null ? null : MOVED_WORDS[row.cause] ?? row.cause
      return `${who} feels ${moved} for ${of}${now}${cause === null ? '' : `: ${cause}`}`
    }
    case 'office_captured': return `${who} was put into a vacant office of ${of}${row.office === null ? '' : ` (office ${row.office})`}${row.by === null ? '' : ` by ${someone(row.by)}`}, and is secretly of ${name(row.for)}`
    case 'seat_opened': return `${of} opened a seat${row.name === null ? '' : `: ${row.name}`}${row.office === null ? '' : ` (office ${row.office})`}`
    case 'seated': return `${who} was seated in ${of}${row.office === null ? '' : ` (office ${row.office})`}${row.by === null ? '' : ` by ${someone(row.by)}`}`
    case 'leader_deposed': return `${together(row.people)}, ${row.people.length} of the ${row.of ?? 'several'} lieutenants of ${of}, put ${who} out as leader${row.held === true ? ', who was in custody' : ''}${row.backedBy.length === 0 ? '' : `, backed by ${together(row.backedBy)}`}; ${someone(row.by)} leads now`
    case 'protection_taken': return `${by.replace('somebody', 'Somebody')} took ${row.amount === null ? 'some' : amount(row.amount)} of protection money for ${of}`
      + `${row.leader === null ? '' : `, led by ${someone(row.leader)}`}, from ${together(row.people).replace('Some people', 'some people')}`
    case 'protection_reported': return `${by.replace('somebody', 'Somebody')} told the court that ${who} took protection money for ${of}`
    case 'gain_shared': return `${of}${row.leader === null ? '' : `, led by ${someone(row.leader)},`} shared what came in: `
      + `${row.amount === null ? 'some' : amount(row.amount)} each to ${together(row.people).replace('Some people', 'some people')}`
    case 'extracted':
    case 'extraction_failed': {
      const doer = by.replace('somebody', 'Somebody')
      const word = row.leader === null || row.leader === row.by ? '' : ` at the word of ${someone(row.leader)}`
      return row.act === 'extracted'
        ? `${doer} got ${who} out of ${name(row.main)}${word}; they are openly of ${of} again`
        : `${doer} tried to get ${who} out of ${name(row.main)}${word} and gave them away as of ${of}`
    }
    case 'adviser_answers': {
      const moved = row.change === null ? 'differently' : `${Math.abs(row.change)} ${row.change < 0 ? 'less' : 'more'}`
      return `${someone(row.leader)}, who leads ${of}, trusts ${who} ${moved} for the advice`
        + `${row.cause === null ? '' : `: ${ADVICE_WORDS[row.cause] ?? row.cause}`}`
    }
    case 'leader_answers': {
      const moved = row.change === null ? 'differently' : `${Math.abs(row.change)} ${row.change < 0 ? 'less' : 'more'}`
      const over = someone(row.over)
      const cause = row.cause === 'exposed' ? `${over}, whom they sent, was found out`
        : row.cause === 'hurt' ? `${over}, whom they sent, was beaten for it`
        : row.cause === 'killed' ? `${over}, one of its own, was killed`
        : row.cause === 'succeeded' ? `what they ordered over ${over.replace('Somebody', 'somebody')} was done`
        : row.cause === 'earned' ? 'they brought money in'
        : row.cause === 'nothing' ? 'nothing came in'
        : row.cause === 'convicted' ? `${over}, whom they sent for money, was found guilty`
        : row.cause === 'dominant' ? 'it is stronger than those against it'
        : row.cause
      return `${of} trusts ${who}, who leads it, ${moved}${cause === null ? '' : `: ${cause}`}`
    }
    case 'order_betrayed': return `${by.replace('somebody', 'Somebody')}, who knew of it at the table of ${of}, told ${someone(row.to).replace('Somebody', 'somebody')} of ${name(row.main)} that ${who} was sent`
    case 'suspected': return `${someone(row.by)}, who leads ${of}, takes ${together(row.people).replace('Some people', 'some people')} to be ${row.change === null ? '' : `${Math.abs(row.change)} `}less loyal: they knew that ${someone(row.over).replace('Somebody', 'somebody')} was sent`
    case 'tested': return `${someone(row.by)}, who leads ${of}, tries ${who} with an order only they know of`
    case 'cleared': return `${someone(row.by)}, who leads ${of}, cleared ${who}: the order did not come out`
    case 'accused': return row.proven === true
      ? `${someone(row.by)}, who leads ${of}, accused ${who}, who had told ${name(row.rival)} of the order: they are found out`
      : `${someone(row.by)}, who leads ${of}, accused ${who}, as the order came out; nothing could be shown of them`
    case 'suspicion_faded': return `${together(row.people)} ${row.people.length === 1 ? 'takes' : 'take'} ${who}${row.organization === null ? '' : ` of ${of}`} to be ${row.by === null ? '' : `${row.by} `}more loyal: nothing new has shown`
    case 'barred': return `${who} is protected: ${barred(row)}`
    case 'coup_attempted': return `${together(row.people)}, ${row.people.length} of the ${row.of ?? 'members'} of ${of}, tried to take it for ${name(row.for)}`
      + `${row.leader === null ? '' : `, led by ${someone(row.leader)}`}`
    case 'coup_succeeded': return `The coup in ${of} won for ${name(row.for)}`
      + `${row.deposed.length === 0 ? '' : `: ${together(row.deposed)} deposed`}`
      + `${row.seated.length === 0 ? '' : `, ${together(row.seated)} seated`}`
    case 'coup_failed': return `The coup in ${of} failed${row.people.length === 0 ? '' : `: ${together(row.people)} were put out of it`}`
    case 'coup_tried': return row.as === 'deposed'
      ? `${who}, deposed by the coup in ${of}, is to be tried by ${name(row.court)}`
      : `${who} is to be tried by ${name(row.court)} for the coup in ${of}`
    case 'coup_trial_bent': return `${who} is not tried for the coup in ${of}: ${name(row.court)} is with ${name(row.for)}`
    case 'leaked': return `${by} moved ${row.amount === null ? 'some' : amount(row.amount)} of what ${of} has to ${name(row.for)}, which controls it`
    case 'favoured': return row.what === 'contract'
      ? `${by} had ${of} buy on ${row.lane ?? 'one lane'}, the offer of ${name(row.for)}, which controls it, and not on ${row.insteadOf ?? 'another'}`
      : `${by} gave work of ${of} to ${together(row.people).replace('Some people', 'some people')}, of ${name(row.for)}, which controls it, over ${together(row.passedOver).replace('Some people', 'some people')}`
    case 'relation_bent': return `${by} made ${of} ${row.was !== null && row.now !== null && row.now < row.was ? 'less' : 'more'} hostile to ${name(row.toward)}`
      + `${row.was === null || row.now === null ? '' : ` (${row.was} to ${row.now})`}, as ${name(row.for)} is`
    case 'merged_openly': return `${of}, controlled by ${name(row.into)}${row.since === null ? '' : ` since tick ${row.since}`}, was merged into it`
      + `${row.by === null ? '' : ` at the asking of ${someone(row.by)}`}`
      + `${row.people.length === 0 ? '' : `: ${together(row.people)} are of ${name(row.into)} now`}`
    case 'merger_denied': return `${of}, controlled by ${name(row.into)}${row.since === null ? '' : ` since tick ${row.since}`}, was not merged into it`
      + `${row.reason === null ? '' : ` (${row.reason})`}`
    case 'broke_away': return `${together(row.people)} broke away from ${name(row.origin)} and founded ${of}`
      + `${row.leader === null ? '' : `, led by ${someone(row.leader)}`}`
      + `${row.figure === null ? '' : `, following ${someone(row.figure)}`}${why(row)}`
    case 'defected_together': return `${together(row.people)} left ${name(row.origin)} together for ${of}${why(row)}`
    case 'breakaway_denied': return `${together(row.people)} would have broken away from ${name(row.origin)}, which lets none be founded out of it${why(row)}`
    case 'inner_group_formed': return `${together(row.people)} formed a group within ${name(row.origin)}`
      + `${row.group === null ? '' : ` (group ${row.group})`}, led by ${someone(row.leader)}`
      + `${row.allowedBy === null ? '' : ` and allowed by ${someone(row.allowedBy)}`}; in secret they are of ${of}, its hidden side${why(row)}`
    case 'inner_group_denied': return `${together(row.people)} would have formed a group within ${name(row.origin)}, led by ${someone(row.leader)}: ${by} did not allow it${why(row)}`
    case 'merged_back': return `${together(row.people)} of ${of} came back to ${name(row.origin)}`
      + `${row.by === null ? '' : `, convinced by ${someone(row.by)}`}`
    case 'recruited': return `${who} of ${name(row.main)} was won over by ${by} and is secretly of ${of}`
    case 'approach_refused': return `${who} of ${name(row.main)} refused ${by}, and knows now that they are of ${of}`
    case 'recognized': return `${by} tried to win over ${who} of ${name(row.main)}: both were secretly of ${of} already, and know it of each other now`
    default: {
      const parts = [row.person === null ? null : who, row.organization === null ? null : of].filter((part) => part !== null)
      return parts.length === 0 ? row.act : `${row.act}: ${parts.join(', ')}`
    }
  }
}

export interface MembershipBelief {
  readonly organization: number
  readonly secret: boolean
  /** When the observer found a secret one out; null for an open one. */
  readonly since: number | null
}

export interface HiddenMembership {
  readonly organization: number
  /** How many people have found it out. */
  readonly knownTo: number
}

export interface BeliefView {
  readonly person: number
  readonly name: string | null
  readonly alive: boolean
  /** The main organization, which everybody knows. */
  readonly main: number | null
  /** Further memberships under way that the observer knows of. */
  readonly known: readonly MembershipBelief[]
  /** Secret memberships under way that the observer does not know of. */
  readonly hidden: readonly HiddenMembership[]
  /** How loyal to the main organization the observer takes them to be; null where there is none. */
  readonly seenLoyalty: number | null
  /** Whether anything moved that view from the ordinary full. */
  readonly seenMoved: boolean
  /** What they feel for the main organization; null where there is none. */
  readonly loyalty: number | null
}

export interface BeliefsView {
  /** Whether the world has people to read at all. */
  readonly recorded: boolean
  readonly observer: { readonly person: number; readonly name: string | null; readonly alive: boolean } | null
  readonly rows: readonly BeliefView[]
  readonly skipped: number
}

const FULL_LOYALTY = 100
const alive = (person: Record<string, unknown>) => person.life === 'alive'
const named = (person: Record<string, unknown>) => typeof person.name === 'string' ? person.name : null

/** What `observer` knows of each other person in this world. */
export function readBeliefs(world: unknown, observer: number): BeliefsView {
  const people = record(record(world)?.people)
  if (people === null) return { recorded: false, observer: null, rows: [], skipped: 0 }
  const self = record(people[String(observer)])
  if (self === null) return { recorded: true, observer: null, rows: [], skipped: 0 }
  const knows = alive(self)
  const rows: BeliefView[] = []
  let skipped = 0
  for (const [key, value] of Object.entries(people)) {
    const person = record(value)
    const id = count(person?.id) ?? (/^\d+$/.test(key) ? Number(key) : null)
    const relations = record(person?.relations)
    if (person === null || id === null || relations === null) { skipped += 1; continue }
    if (id === observer) continue
    const main = count(relations.membership)
    const known: MembershipBelief[] = []
    const hidden: HiddenMembership[] = []
    for (const entry of list(relations.affiliations)) {
      const row = record(entry)
      const organization = count(row?.organization)
      if (row === null || organization === null) { skipped += 1; continue }
      if (row.ended !== undefined && row.ended !== null) continue
      const secret = row.secret === true
      const knownTo = record(row.known_to) ?? {}
      const since = count(knownTo[String(observer)])
      if (!secret) { if (knows) known.push({ organization, secret, since: null }); continue }
      if (knows && since !== null) known.push({ organization, secret, since })
      else hidden.push({ organization, knownTo: Object.keys(knownTo).length })
    }
    const seen = count(record(relations.seen)?.[String(observer)])
    rows.push({
      person: id, name: named(person), alive: alive(person), main, known, hidden,
      seenLoyalty: main === null ? null : seen ?? FULL_LOYALTY,
      seenMoved: main !== null && seen !== null,
      loyalty: main === null ? null : count(relations.loyalty) ?? FULL_LOYALTY,
    })
  }
  rows.sort((a, b) => a.person - b.person)
  return { recorded: true, observer: { person: observer, name: named(self), alive: knows }, rows, skipped }
}

/** What loyalty has done and the regime still keeps: one row per record. */
export type StandingRow =
  | { readonly kind: 'hold'; readonly organization: number; readonly by: number; readonly since: number; readonly merged: number | null; readonly denied: string | null }
  | { readonly kind: 'coup'; readonly organization: number; readonly for: number; readonly tick: number; readonly leader: number; readonly people: readonly number[]; readonly won: boolean }
  | { readonly kind: 'breakaway'; readonly organization: number; readonly origin: number; readonly tick: number; readonly leader: number; readonly causes: readonly string[]; readonly merged: number | null }
  | { readonly kind: 'denial'; readonly organization: number; readonly tick: number }
  | { readonly kind: 'bent'; readonly case: string; readonly by: number; readonly for: number; readonly term: number | null; readonly held: number | null; readonly destroyed: boolean }
  | { readonly kind: 'test'; readonly organization: number; readonly of: number; readonly by: number; readonly since: number }

export const STANDING_KEYS = ['holds', 'coups', 'breakaways', 'breakaway_denials', 'bent', 'loyalty_tests'] as const
export type StandingKey = typeof STANDING_KEYS[number]

export interface StandingView {
  readonly rows: readonly StandingRow[]
  readonly skipped: number
  /** The kinds this regime state does not give: not known, which is not none. */
  readonly unknown: readonly StandingKey[]
}

function numbered(entries: Record<string, unknown>): [number, unknown][] {
  return Object.entries(entries)
    .map(([key, value]): [number | null, unknown] => [/^\d+$/.test(key) ? Number(key) : null, value])
    .sort((a, b) => (a[0] ?? Infinity) - (b[0] ?? Infinity)) as [number, unknown][]
}

/**
 * Reads the snapshot's `scenario.regime_state` for what loyalty has done: the
 * organizations controlled from inside, coups, foundings and their denials,
 * the cases a controller bent and whom a leader is trying. A key that is absent is unknown; a record
 * that cannot be read is skipped and counted.
 */
export function readStanding(regimeState: unknown): StandingView {
  const state = record(regimeState)
  const rows: StandingRow[] = []
  const unknown: StandingKey[] = []
  let skipped = 0
  const each = (key: StandingKey, read: (id: number | null, name: string, value: unknown) => StandingRow | null) => {
    const entries = record(state?.[key])
    if (entries === null) { unknown.push(key); return }
    const ordered: [number | null, string, unknown][] = key === 'bent'
      ? Object.keys(entries).sort().map((name) => [null, name, entries[name]])
      : numbered(entries).map(([id, value]) => [id, String(id), value])
    for (const [id, name, value] of ordered) {
      const row = read(id, name, value)
      if (row === null) skipped += 1
      else rows.push(row)
    }
  }
  each('holds', (organization, _name, value) => {
    const held = record(value)
    const by = count(held?.by)
    const since = count(held?.since)
    if (organization === null || by === null || since === null) return null
    return { kind: 'hold', organization, by, since, merged: count(held?.merged), denied: typeof held?.denied === 'string' ? held.denied : null }
  })
  each('coups', (organization, _name, value) => {
    const plot = record(value)
    const side = count(plot?.organization)
    const tick = count(plot?.tick)
    const leader = count(plot?.leader)
    if (organization === null || side === null || tick === null || leader === null || typeof plot?.won !== 'boolean') return null
    return { kind: 'coup', organization, for: side, tick, leader, people: list(plot.people).map(count).filter((id): id is number => id !== null), won: plot.won }
  })
  each('breakaways', (organization, _name, value) => {
    const broke = record(value)
    const origin = count(broke?.origin)
    const tick = count(broke?.tick)
    const leader = count(broke?.leader)
    if (organization === null || origin === null || tick === null || leader === null) return null
    return { kind: 'breakaway', organization, origin, tick, leader, causes: list(broke?.causes).filter((cause): cause is string => typeof cause === 'string'), merged: count(broke?.merged) }
  })
  each('breakaway_denials', (organization, _name, value) => {
    const tick = count(value)
    return organization === null || tick === null ? null : { kind: 'denial', organization, tick }
  })
  each('bent', (_id, name, value) => {
    const bent = record(value)
    const by = count(bent?.by)
    const side = count(bent?.for)
    if (by === null || side === null) return null
    return { kind: 'bent', case: name, by, for: side, term: count(bent?.term), held: count(bent?.held), destroyed: bent?.destroyed === true }
  })
  each('loyalty_tests', (organization, _name, value) => {
    const test = record(value)
    const of = count(test?.of)
    const by = count(test?.by)
    const since = count(test?.since)
    return organization === null || of === null || by === null || since === null ? null : { kind: 'test', organization, of, by, since }
  })
  return { rows, skipped, unknown }
}

/** One standing record in words. */
export function describeStanding(row: StandingRow, name: (id: number | null) => string): string {
  switch (row.kind) {
    case 'hold':
      if (row.merged !== null) return `${name(row.organization)} was controlled from inside by ${name(row.by)} from tick ${row.since} and merged into it at tick ${row.merged}`
      return `${name(row.organization)} is controlled from inside by ${name(row.by)} since tick ${row.since}${row.denied === null ? '' : `; merging it was refused (${row.denied})`}`
    case 'coup': {
      const others = row.people.filter((id) => id !== row.leader)
      const company = others.length === 0 ? 'alone' : `with ${others.map((id) => `Person ${id}`).join(', ')}`
      return `A coup for ${name(row.for)} ${row.won ? 'took' : 'failed in'} ${name(row.organization)} at tick ${row.tick}, led by Person ${row.leader} ${company}`
    }
    case 'breakaway': {
      const founded = `${name(row.organization)} was founded out of ${name(row.origin)} at tick ${row.tick}, led by Person ${row.leader}`
      const why = row.causes.length === 0 ? '' : ` (${row.causes.join(', ')})`
      return `${founded}${why}${row.merged === null ? '' : `, and merged back at tick ${row.merged}`}`
    }
    case 'denial':
      return `${name(row.organization)} denied a founding out of it at tick ${row.tick}`
    case 'test':
      return `Person ${row.by}, who leads ${name(row.organization)}, is trying Person ${row.of} with an order only they know of since tick ${row.since}`
    case 'bent': {
      const did = [
        ...(row.destroyed ? ['destroyed the record'] : []),
        ...(row.held !== null ? [`held the evidence back ${row.held} ticks`] : []),
        ...(row.term !== null ? [`shortened the term to ${row.term} ticks`] : []),
      ]
      return `Case ${row.case}: Person ${row.by} ${did.length === 0 ? 'bent the case' : did.join(' and ')} for ${name(row.for)}`
    }
  }
}

