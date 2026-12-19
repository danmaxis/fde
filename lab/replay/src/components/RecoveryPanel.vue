<script setup lang="ts">
/**
 * Read-only "Debts and recovery" view.
 *
 * Debts, acts without legal authority, robberies with what was returned, the
 * collector's withheld turns and a lender's strain are projections of an
 * already recorded World and event window. The panel decides nothing: a
 * snapshot without the journal is "not recorded", which is not "none".
 */
import { computed } from 'vue'

import { formatQuantity } from '../model/quantity'
import { readRecovery, type AtLargeView, type CaseActView, type CustodyView, type DebtView, type HeldView, type LostShipmentView, type OffenceView, type Party } from '../model/recovery'

const props = withDefaults(defineProps<{
  /** Serialized World (replay frame or live snapshot); may be unreadable. */
  world: unknown
  /** Runtime-recorded event window. */
  events?: readonly unknown[]
  quantityScale: number
  /** The snapshot's `scenario.regime_state`; absent from a server that does not give it. */
  regimeState?: unknown
  /** What was saved cannot tell who is at large from custody now: nobody is listed as such. */
  custodyUnknown?: boolean
}>(), { events: () => [], regimeState: undefined, custodyUnknown: false })

const read = computed(() => readRecovery(props.world, props.events, props.regimeState))
const view = computed(() => props.custodyUnknown
  ? { ...read.value, atLarge: read.value.atLarge.filter((row) => row.from !== 'custody') }
  : read.value)
const amount = (scaled: number) => formatQuantity(scaled, props.quantityScale)
const who = (party: Party | null) => party === null ? 'Unknown' : `${party.kind === 'person' ? 'Person' : 'Organization'} ${party.id}`
const ACTS: Record<OffenceView['act'], string> = { taking: 'Taking', injury: 'Injury', bondage: 'Bondage', killing: 'Killing', hostage: 'Hostage taken' }

const COURT_ACTS: Record<string, string> = {
  opened: 'Case opened', hearing: 'Hearing', convicted: 'Found guilty', acquitted: 'Found innocent',
  investigating: 'The investigation was taken up', investigated: 'The investigation was finished',
  trusted_again: 'Found innocent: trusted again by those who know of it',
  detained: 'Taken into custody', released: 'Released: term served', closed: 'Case closed',
  unexecuted: 'Sentence stands: nobody will carry it out',
  lapsed: 'Lapsed: the records are gone and nobody is left who knows of it',
  lapsed_unproven: 'Lapsed: the evidence cannot be used',
  sentence_bent: 'A shorter term was given: somebody in the court serves their organization',
  record_held: 'The evidence was held back by somebody in the court who serves their organization',
  record_destroyed: 'The evidence was destroyed by somebody in the court who serves their organization',
  relieved: 'Not brought to the court: somebody in the police serves their organization',
  hidden: 'Not taken: somebody in the police serves their organization',
  resisted: 'Resisted being taken', misconduct: 'Misconduct in custody', escaped: 'Escaped from custody',
  recaptured: 'Brought back to custody', walked_free: 'Walked free: nobody is left to hold them',
  escape_failed: 'Tried to escape and failed',
  got_away: 'Resisted and got away', hurt_resisting: 'Hurt resisting being taken',
  contraband: 'Got hold of a tool', contraband_found: 'A search found their tool',
  tunnel_found: 'A search found their tunnel', tunnelled: 'Got out through a tunnel',
  followed: 'Followed somebody else out', solitary: 'Put in solitary', riot: 'Riot in the jail',
  work_refused: 'Refused to work inside', paroled: 'Released on parole', parole_denied: 'Parole denied',
  parole_ended: 'Parole ended',
  joined_gang: 'Joined a gang inside', gang_formed: 'Founded a gang inside with others',
  housed: 'Given a block', solitary_full: 'Solitary is full: stays in the block',
  work_idle: 'No work: the workshop has nothing to work with',
  bribe_brought: 'Was brought something to bribe with', bribed: 'Bribed the officer searching',
  riot_damage: 'The riot destroyed goods of the jail', places_wrecked: 'The riot wrecked places in the jail',
  records_burned: "The riot burned the records of the court", riot_hurt: 'Hurt in the riot',
  riot_killed: 'Killed in the riot', repaired: 'A wrecked place of the jail was mended',
  recruited: 'Taken into a rival organization in secret',
  approach_reported: 'Reported a rival organization approaching them',
  recruiter_beaten: 'Beaten for approaching somebody of a rival organization',
  recruiter_isolated: 'Put in solitary for approaching somebody of a rival organization',
  work_unpaid: 'No work: the workshop cannot pay the wage',
  weapon_found: 'A search found their weapon', weapon_taken: 'Took the weapon of somebody they beat',
  weapon_passed: 'Handed their weapon to a fellow member',
  riot_looted: 'Carried off goods of the jail in the riot', loot_found: 'A search found what they carried off',
}
type CourtRow = Pick<CaseActView, 'act' | 'guard' | 'against' | 'why' | 'wage' | 'paid' | 'rest'> &
  Partial<Pick<CaseActView, 'kind' | 'killed' | 'by' | 'to' | 'amount' | 'until'>>
/** The recorded act in words; an act this view does not know is shown as recorded. */
function courtAct(row: CourtRow): string {
  const guard = row.guard === null ? 'a guard' : `guard Person ${row.guard}`
  const Guard = guard.charAt(0).toUpperCase() + guard.slice(1)
  if (row.act === 'guard_injured') return `Injured ${guard} breaking out`
  if (row.act === 'guard_killed') return `Killed ${guard} breaking out`
  if (row.act === 'guard_seized') return `Took ${guard} hostage breaking out`
  if (row.act === 'hostage_freed') {
    if (row.why === 'ransomed') return `Let ${guard} go for a ransom`
    if (row.why === 'recaptured') return `${Guard} freed on their capture`
    if (row.why === 'captor_dead') return `${Guard} freed: the captor is dead`
    return `Let ${guard} go`
  }
  if (row.act === 'hostage_escaped') return `${Guard} got away from them`
  if (row.act === 'hostage_fought') return `${Guard} fought them and ${row.why === 'won' ? 'won' : 'lost'}`
  if (row.act === 'treated_harder') return `Treated harder by ${guard}`
  if (row.act === 'guard_left') return `${Guard} left the service afterwards`
  if (row.act === 'hostage_turned') return `Sent ${guard} back to serve their organization in secret`
  if (row.act === 'hostage_harmed') return `Hurt the hostage, ${guard}`
  if (row.act === 'hostage_killed') return `Killed the hostage, ${guard}`
  if (row.act === 'ransom_asked') return `A ransom was asked for ${guard}`
  if (row.act === 'held_back') return row.against === null ? 'Held back from a fight' : `Held back from fighting Person ${row.against}`
  if (row.act === 'fight' && row.killed === true) return row.against === null ? 'Killed somebody in a fight' : `Killed Person ${row.against} in a fight`
  if (row.act === 'fight') return row.against === null ? 'Fought somebody inside' : `Fought Person ${row.against}`
  if (row.act === 'contraband' && row.kind === 'weapon') return 'Got hold of a weapon'
  if (row.act === 'weapon_taken' && row.against !== null) return `Took the weapon of Person ${row.against}, whom they beat`
  if (row.act === 'weapon_passed' && typeof row.to === 'number') return `Handed their weapon to Person ${row.to}`
  if (row.act === 'riot_looted' && typeof row.amount === 'number') return `Carried off ${amount(row.amount)} of the jail in the riot`
  if (row.act === 'loot_found' && typeof row.amount === 'number') return `A search found ${amount(row.amount)} they carried off`
  if (row.act === 'recruiter_beaten' || row.act === 'recruiter_isolated') {
    const whom = row.against === null ? 'somebody' : `Person ${row.against}`
    const start = row.act === 'recruiter_beaten'
      ? typeof row.by === 'number' ? `Beaten by Person ${row.by}` : 'Beaten'
      : typeof row.until === 'number' ? `Put in solitary until tick ${row.until}` : 'Put in solitary'
    return `${start} for approaching ${whom} of a rival organization`
  }
  if (row.act === 'investigating' && typeof row.by === 'number') {
    return `Person ${row.by} took up the investigation${typeof row.until === 'number' ? `, until tick ${row.until}` : ''}`
  }
  if (row.act === 'investigated' && typeof row.by === 'number') return `Person ${row.by} finished the investigation`
  if (row.act === 'worked') {
    return row.wage === null ? 'Worked inside'
      : `Worked inside: ${amount(row.wage)} earned, ${amount(row.paid ?? 0)} to the debt`
  }
  if (row.act === 'parole_revoked') {
    return row.rest === null ? 'Parole revoked' : `Parole revoked: ${row.rest} ticks left to serve`
  }
  return COURT_ACTS[row.act] ?? row.act
}
function kind(debt: DebtView): string {
  if (debt.cause === 'contract_penalty') return `${debt.kind} (penalty)`
  if (debt.cause === 'contract_failure_penalty') return `${debt.kind} (penalty for failing the contract)`
  return debt.kind
}
function atLargeLine(row: AtLargeView): string {
  return row.from === 'custody'
    ? `Person ${row.person} · escaped from custody at tick ${row.since} · case ${row.caseId}`
    : `Person ${row.person} · fled servitude at tick ${row.since} · debt ${row.obligation}`
}
function lostLine(row: LostShipmentView): string {
  return `Shipment ${row.shipment} · lost at tick ${row.tick} · route loses ${row.lossPpm / 10_000}% · draw ${row.draw}`
}
function terms(debt: DebtView): string {
  if (debt.ratePpm === null) return 'no interest'
  const percent = debt.ratePpm / 10_000
  return `${percent}% ${debt.compound ? 'compound' : 'simple'}`
}
function servitude(debt: DebtView): string {
  const served = debt.servitude
  if (served === null) return '—'
  if (served.servant !== null) {
    const terms = served.unending ? 'no terms, until paid' : `${served.forced ? 'may not leave' : 'may leave'}, tick ${served.since} to ${served.until}`
    return `hostage Person ${served.servant} works it off for account ${served.employer}: ${terms}`
  }
  const how = served.forced ? `by court order ${served.order ?? '?'}` : 'voluntary'
  return `${how}, for account ${served.employer}, tick ${served.since} to ${served.until}`
}
function heldLine(held: HeldView): string {
  const doing = held.state === 'serving' ? `works the debt off for account ${held.employer}`
    : held.state === 'forced' ? `forced to work for account ${held.employer}` : 'held'
  const over = held.debtor === null ? `debt ${held.obligation}` : `debt ${held.obligation} of Person ${held.debtor}`
  return `Person ${held.person} · ${doing} · over ${over} · since tick ${held.since}`
}
function custodyLine(row: CustodyView): string {
  const paid = row.amount === null ? 'not recorded' : formatQuantity(row.amount, props.quantityScale)
  const employer = row.employer === null ? '' : ` for account ${row.employer}`
  const until = row.until === null ? '' : ` until tick ${row.until}`
  switch (row.what) {
    case 'abducted': return 'Taken hostage'
    case 'offered': return `Offered to work the debt off${employer}${row.terms === null ? '' : ` on ${row.terms} terms`}`
    case 'pressed': return `Put to work by force${employer}`
    case 'sentenced': return `Sentenced to servitude${employer}${until}${row.order === null ? '' : ` by order ${row.order}`}`
    case 'indentured': return `Entered servitude on their own${employer}${until}`
    case 'served': return `Paid from their work: ${paid}`
    case 'discharged': return `Term served, written off: ${paid}`
    case 'expired': return `Term served, still owed: ${paid}`
    case 'left': return `Paid the debt off and left: ${paid}`
    case 'fled': return 'Fled the servitude'
    case 'recaptured': return `Fled and brought back after ${row.away ?? '?'} ticks away${until}`
    case 'freed': return row.order === null ? 'Freed' : `Freed by order ${row.order}`
  }
}
function hostages(debt: DebtView): string {
  if (debt.hostages.length === 0) return '—'
  return debt.hostages.map((held) => `Person ${held.person} since tick ${held.since}`).join(', ')
}
function lateness(debt: DebtView): string {
  if (debt.lateTicks === null) return '—'
  return debt.lateTicks === 0 ? 'not due' : `${debt.lateTicks} ${debt.lateTicks === 1 ? 'tick' : 'ticks'} late`
}
function detail(offence: OffenceView): string {
  if (offence.act === 'taking') return `${amount(offence.taken)} of resource ${offence.resource ?? '?'}`
  if (offence.act === 'injury') return `heals at tick ${offence.healsAt}`
  if (offence.act === 'killing') return 'killed'
  if (offence.act === 'hostage') return 'held over the debt'
  return `bound to account ${offence.boundTo}`
}
</script>

<template>
  <section class="recovery" aria-labelledby="recovery-title">
    <h2 id="recovery-title">Debts and recovery</h2>
    <p v-if="!view.recorded" class="recovery__note">This snapshot does not record debts.</p>
    <p v-if="view.skipped > 0" class="recovery__note" role="status">
      {{ view.skipped }} {{ view.skipped === 1 ? 'row' : 'rows' }} could not be read and {{ view.skipped === 1 ? 'is' : 'are' }} not shown.
    </p>

    <template v-if="view.recorded">
      <h3>Debts</h3>
      <p v-if="view.debts.length === 0">No debt on record.</p>
      <div v-else class="recovery__scroll">
        <table>
          <thead>
            <tr><th>Debt</th><th>Kind</th><th>Debtor</th><th>Creditor</th><th>Lent</th><th>Owed, principal</th><th>Owed, interest</th><th>Terms</th><th>Due at tick</th><th>Status</th><th>Lateness</th><th>Servitude</th><th>Hostages on record</th></tr>
          </thead>
          <tbody>
            <tr v-for="debt in view.debts" :key="debt.id" :data-status="debt.status">
              <td>{{ debt.id }}</td><td>{{ kind(debt) }}</td><td>{{ who(debt.debtor) }}</td><td>{{ who(debt.creditor) }}</td>
              <td class="num">{{ amount(debt.principal) }}</td><td class="num">{{ amount(debt.owedPrincipal) }}</td>
              <td class="num">{{ amount(debt.owedInterest) }}</td><td>{{ terms(debt) }}</td><td class="num">{{ debt.dueAt }}</td>
              <td>{{ debt.status }}</td><td>{{ lateness(debt) }}</td><td>{{ servitude(debt) }}</td><td>{{ hostages(debt) }}</td>
            </tr>
          </tbody>
        </table>
      </div>

      <h3>Held now</h3>
      <p v-if="view.held.length === 0">Nobody is held over an open debt.</p>
      <ul v-else>
        <li v-for="held in view.held" :key="`${held.obligation}-${held.person}`">{{ heldLine(held) }}</li>
      </ul>

      <h3>Acts without legal authority</h3>
      <p v-if="view.offences.length === 0">No act without legal authority on record.</p>
      <div v-else class="recovery__scroll">
        <table>
          <thead><tr><th>Tick</th><th>Act</th><th>By</th><th>For</th><th>Against</th><th>Debt</th><th>Detail</th></tr></thead>
          <tbody>
            <tr v-for="offence in view.offences" :key="offence.sequence">
              <td class="num">{{ offence.tick }}</td><td>{{ ACTS[offence.act] }}</td><td>Person {{ offence.hand }}</td>
              <td>{{ who(offence.offender) }}</td><td>{{ who(offence.victim) }}</td>
              <td class="num">{{ offence.obligation ?? '—' }}</td><td>{{ detail(offence) }}</td>
            </tr>
          </tbody>
        </table>
      </div>
    </template>

    <h3>Robberies</h3>
    <p v-if="view.robberies.length === 0">No robbery on record.</p>
    <div v-else class="recovery__scroll">
      <table>
        <thead><tr><th>Tick</th><th>Robber</th><th>Victim</th><th>Taken</th><th>Returned</th><th>Outstanding</th></tr></thead>
        <tbody>
          <tr v-for="robbery in view.robberies" :key="robbery.sequence">
            <td class="num">{{ robbery.tick }}</td><td>Person {{ robbery.robber }}</td><td>{{ who(robbery.victim) }}</td>
            <td class="num">{{ amount(robbery.taken) }}</td><td class="num">{{ amount(robbery.returned) }}</td>
            <td class="num">{{ amount(robbery.outstanding) }}</td>
          </tr>
        </tbody>
      </table>
    </div>

    <template v-if="view.collector.length > 0">
      <h3>Collector: steps withheld</h3>
      <ul>
        <li v-for="turn in view.collector" :key="`${turn.tick}-${turn.profile}`">
          Tick {{ turn.tick }} · profile {{ turn.profile }} · Person {{ turn.collector }} · {{ turn.stance }}
          · turn {{ turn.turns }} withheld<span v-if="turn.debts !== null"> · {{ turn.debts }} debts due</span>
          <strong v-if="turn.replacedBy !== null"> · Dismissed, replaced by Person {{ turn.replacedBy }}</strong>
          <strong v-else-if="turn.noSuccessor"> · Nobody to replace them</strong>
        </li>
      </ul>
    </template>

    <template v-if="view.custody.length > 0">
      <h3>Servitude and hostages, as recorded</h3>
      <ul>
        <li v-for="(row, index) in view.custody" :key="index">
          Tick {{ row.tick }} · Person {{ row.person }} ({{ row.hostage ? 'hostage' : 'debtor' }}) · debt {{ row.obligation }}
          · {{ custodyLine(row) }}<span v-if="row.offence !== null"> · offence {{ row.offence }}</span>
        </li>
      </ul>
    </template>

    <template v-if="view.refused.length > 0">
      <h3>Orders an executor refused or had nobody to carry out</h3>
      <ul>
        <li v-for="(row, index) in view.refused" :key="index">
          Tick {{ row.tick }} · {{ row.order }} order against Person {{ row.debtor }} · debt {{ row.obligation }}
          <template v-if="row.refusedBy.length > 0">· refused by {{ row.refusedBy.map((id) => `Organization ${id}`).join(', ') }}</template>
          <template v-if="row.nobodyAt">· nobody fit to carry it out at {{ row.nobodyAt.map((id) => `Organization ${id}`).join(', ') }}</template>
          · {{ row.executor === null ? 'nobody else appointed: the order stands unexecuted' : `carried out by Organization ${row.executor}` }}
        </li>
      </ul>
    </template>

    <template v-if="view.cases.length > 0">
      <h3>Court cases, as recorded</h3>
      <ul>
        <li v-for="(row, index) in view.cases" :key="index">
          Tick {{ row.tick }} · case {{ row.caseId }} · Person {{ row.person }}<span v-if="row.obligation !== null"> · debt {{ row.obligation }}</span>
          · {{ courtAct(row) }}
        </li>
      </ul>
    </template>

    <p v-if="custodyUnknown" class="panel-lead">Who is at large from custody now is not known here.</p>
    <template v-if="view.atLarge.length > 0">
      <h3>At large</h3>
      <ul>
        <li v-for="(row, index) in view.atLarge" :key="index">{{ atLargeLine(row) }}</li>
      </ul>
    </template>

    <template v-if="view.lostShipments.length > 0">
      <h3>Shipments lost on the way</h3>
      <ul>
        <li v-for="row in view.lostShipments" :key="row.shipment">{{ lostLine(row) }}</li>
      </ul>
    </template>

    <template v-if="view.strain.length > 0">
      <h3>Lender under strain</h3>
      <ul>
        <li v-for="turn in view.strain" :key="`${turn.tick}-${turn.lender}`">
          Tick {{ turn.tick }} · {{ turn.lender }} · steps reached {{ turn.advanceTicks }} ticks earlier
        </li>
      </ul>
    </template>
  </section>
</template>

<style scoped>
.recovery { display: grid; gap: 0.6rem; min-width: 0; }
.recovery__note { color: var(--ink-muted); }
.recovery__scroll { overflow-x: auto; min-width: 0; }
table { border-collapse: collapse; font-size: 0.85rem; }
th, td { text-align: left; padding: 0.25rem 0.6rem; border-bottom: 1px solid var(--line); white-space: nowrap; }
.num { text-align: right; font-variant-numeric: tabular-nums; }
tr[data-status='settled'], tr[data-status='written_off'] { color: var(--ink-muted); }
ul { display: grid; gap: 0.3rem; padding-left: 1.2rem; }
</style>
