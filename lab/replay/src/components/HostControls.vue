<script setup lang="ts">
import { computed, ref } from 'vue'

import {
  collectorStancePayload, fleeServitudePayload, leaveServitudePayload, loseRecordsPayload, loseCourtRecordsPayload, plantAgentPayload, destroyLocationPayload, contractPayload, hostCommandStateLabel as stateLabel, injectPayload, justicePayload, parseContractInput,
  parseJusticeInput, parseRouteObservation, robPayload, routePayload, startTravelPayload, statusPayload,
  type CollectorStanceName, type HostCommandView, type HostPayload, type StatusChange,
} from '../model/hostCommands'
import { parseWholeUnits } from '../model/quantity'

/**
 * Host command requests. Every button only asks the server to enqueue an
 * audited command; whether the runtime applied or refused it is read back from
 * the recorded events by the parent and shown here as a separate state.
 */
const props = defineProps<{
  canControl: boolean
  tick: number
  quantityScale: number
  people: readonly { readonly id: number; readonly label: string }[]
  commands: readonly HostCommandView[]
  error: string | null
}>()
const emit = defineEmits<{ submit: [payload: HostPayload] }>()

const account = ref('')
const resource = ref('')
const amount = ref('')
const cause = ref('host resupply')
const person = ref('')
const justice = ref('')
const route = ref('')
const travelActor = ref('')
const travelRouteId = ref('')
const contract = ref('')
const observedRouteId = ref<string | null>(null)
const robber = ref('')
const robFrom = ref('')
const robTo = ref('')
const robResource = ref('1')
const robAmount = ref('')
const stanceProfile = ref('')
const lostLender = ref('')
const lostCourt = ref('')
const agent = ref('')
const agentOrganization = ref('')
const agentLoyalty = ref('80')
const agentSecret = ref(true)
const destroyed = ref('')
const leavePerson = ref('')
const leaveDebt = ref('')
const stanceCollector = ref('')
const stanceUntil = ref('')
const localError = ref<string | null>(null)

const integer = (value: string) => /^\d+$/.test(value) ? Number(value) : NaN
const amountScaled = computed(() => parseWholeUnits(amount.value.trim(), props.quantityScale))
const resupplyValid = computed(() => Number.isSafeInteger(integer(account.value)) &&
  Number.isSafeInteger(integer(resource.value)) && amountScaled.value !== null && amountScaled.value > 0 &&
  cause.value.trim().length > 0)
const selectedPerson = computed(() => person.value !== '' ? integer(person.value) : (props.people[0]?.id ?? NaN))

function resupply(): void {
  localError.value = null
  if (!resupplyValid.value || amountScaled.value === null) return
  emit('submit', injectPayload({ account: integer(account.value), resource: integer(resource.value),
    amount: amountScaled.value, cause: cause.value.trim() }))
}

function status(change: StatusChange): void {
  localError.value = null
  const subject = selectedPerson.value
  if (!Number.isSafeInteger(subject)) { localError.value = 'Choose a person first'; return }
  // The host supplies the next tick as the observation time; the runtime decides what follows.
  const observedAt = props.tick + 1
  emit('submit', statusPayload({ inputId: `ui-${change}-${subject}-t${observedAt}`, subject, observedAt, change }))
}

function submitJustice(): void {
  const parsed = parseJusticeInput(justice.value)
  localError.value = parsed.ok ? null : parsed.error
  if (parsed.ok) emit('submit', justicePayload(parsed.input))
}

const travelValid = computed(() => Number.isSafeInteger(integer(travelActor.value)) && travelRouteId.value.trim().length > 0)

function submitRoute(): void {
  const parsed = parseRouteObservation(route.value)
  localError.value = parsed.ok ? null : parsed.error
  if (!parsed.ok) return
  observedRouteId.value = parsed.input.route_id
  emit('submit', routePayload(parsed.input))
}

function useObservedRoute(): void {
  if (observedRouteId.value !== null) travelRouteId.value = observedRouteId.value
}

function startTravel(): void {
  localError.value = null
  const actor = integer(travelActor.value)
  if (!Number.isSafeInteger(actor)) { localError.value = 'Travel actor must be a nonnegative integer person ID'; return }
  if (travelRouteId.value.trim().length === 0) { localError.value = 'Travel needs an observed route ID'; return }
  emit('submit', startTravelPayload({ actor, routeId: travelRouteId.value.trim() }))
}

const robAmountScaled = computed(() => parseWholeUnits(robAmount.value.trim(), props.quantityScale))
const robValid = computed(() => [robber, robFrom, robTo, robResource].every((field) => Number.isSafeInteger(integer(field.value))) &&
  robFrom.value !== robTo.value && robAmountScaled.value !== null && robAmountScaled.value > 0)
const stanceValid = computed(() => stanceProfile.value.trim().length > 0 && Number.isSafeInteger(integer(stanceCollector.value)))
const delayValid = computed(() => stanceValid.value && integer(stanceUntil.value) > props.tick + 1)

function rob(): void {
  localError.value = null
  if (!robValid.value || robAmountScaled.value === null) return
  emit('submit', robPayload({ robber: integer(robber.value), from: integer(robFrom.value), to: integer(robTo.value),
    resource: integer(robResource.value), amount: robAmountScaled.value }))
}

const leaveValid = computed(() => Number.isSafeInteger(integer(leavePerson.value)) && integer(leavePerson.value) >= 0 &&
  Number.isSafeInteger(integer(leaveDebt.value)) && integer(leaveDebt.value) >= 1)
function leaveServitude(): void {
  localError.value = null
  if (!leaveValid.value) { localError.value = 'Give the person ID and the debt ID'; return }
  emit('submit', leaveServitudePayload({ person: integer(leavePerson.value), obligation: integer(leaveDebt.value) }))
}

function fleeServitude(): void {
  localError.value = null
  if (!leaveValid.value) { localError.value = 'Give the person ID and the debt ID'; return }
  emit('submit', fleeServitudePayload({ person: integer(leavePerson.value), obligation: integer(leaveDebt.value) }))
}

function loseRecords(): void {
  localError.value = null
  if (!lostLender.value.trim()) { localError.value = 'Give the lender ID'; return }
  emit('submit', loseRecordsPayload({ lender: lostLender.value.trim() }))
}

const isId = (text: string) => /^\d+$/.test(text.trim()) && Number.isSafeInteger(Number(text.trim()))
function loseCourtRecords(): void {
  localError.value = null
  if (!isId(lostCourt.value)) { localError.value = 'Give the court organization ID'; return }
  emit('submit', loseCourtRecordsPayload({ court: Number(lostCourt.value.trim()) }))
}
const isLoyalty = (text: string) => isId(text) && Number(text.trim()) <= 100
function plantAgent(): void {
  localError.value = null
  if (!isId(agent.value) || !isId(agentOrganization.value)) { localError.value = 'Give the person ID and the organization ID'; return }
  if (!isLoyalty(agentLoyalty.value)) { localError.value = 'Loyalty is a whole number from 0 to 100'; return }
  emit('submit', plantAgentPayload({
    person: Number(agent.value.trim()), organization: Number(agentOrganization.value.trim()),
    secret: agentSecret.value, loyalty: Number(agentLoyalty.value.trim()),
  }))
}
function destroyLocation(): void {
  localError.value = null
  if (!isId(destroyed.value)) { localError.value = 'Give the location ID'; return }
  emit('submit', destroyLocationPayload({ location: Number(destroyed.value.trim()) }))
}

function stance(name: CollectorStanceName): void {
  localError.value = null
  if (!stanceValid.value) { localError.value = 'Give the recovery profile ID and the collector ID'; return }
  if (name === 'delay' && !delayValid.value) { localError.value = `A delay must end after the apply tick (tick ${props.tick + 1})`; return }
  emit('submit', collectorStancePayload({ profile: stanceProfile.value.trim(), collector: integer(stanceCollector.value),
    stance: name, until: name === 'delay' ? integer(stanceUntil.value) : undefined }))
}

function submitContract(): void {
  const parsed = parseContractInput(contract.value)
  localError.value = parsed.ok ? null : parsed.error
  if (parsed.ok) emit('submit', contractPayload(parsed.input))
}
</script>

<template>
  <section aria-labelledby="host-title" class="host">
    <h2 id="host-title">Host commands · audited requests</h2>
    <p>
      These controls ask the server to enqueue a command. Acceptance is not execution: a command is applied or
      refused by the runtime at the next step, and that audit event is what changes the state shown below.
      Person-status and route observation times are that apply tick (tick {{ tick + 1 }}).
    </p>
    <p v-if="error || localError" class="host__error" role="alert" data-testid="host-error">{{ error ?? localError }}</p>

    <fieldset>
      <legend>Resupply</legend>
      <label>Resupply account (ID) <input v-model="account" type="number" min="0" step="1" :disabled="!canControl"></label>
      <label>Resupply resource (ID) <input v-model="resource" type="number" min="0" step="1" :disabled="!canControl"></label>
      <label>Resupply amount (whole units) <input v-model="amount" type="text" inputmode="decimal" :disabled="!canControl"></label>
      <label>Resupply cause <input v-model="cause" type="text" :disabled="!canControl"></label>
      <button :disabled="!canControl || !resupplyValid" @click="resupply">Queue resupply</button>
    </fieldset>

    <fieldset>
      <legend>Person status</legend>
      <label>Status person
        <select v-model="person" :disabled="!canControl">
          <option v-for="entry in people" :key="entry.id" :value="String(entry.id)">{{ entry.label }}</option>
        </select>
      </label>
      <button :disabled="!canControl || people.length === 0" @click="status('detained')">Queue custody</button>
      <button :disabled="!canControl || people.length === 0" @click="status('released')">Queue release</button>
      <button :disabled="!canControl || people.length === 0" @click="status('dead')">Queue death</button>
    </fieldset>

    <fieldset>
      <legend>Justice</legend>
      <label>Justice input (JSON)
        <textarea v-model="justice" rows="6" spellcheck="false" :disabled="!canControl"
          placeholder='{"input_id":"…","observed_at":0,"source":"host","proof":"…","command":{"kind":"…"}}' />
      </label>
      <button :disabled="!canControl || justice.trim() === ''" @click="submitJustice">Queue justice input</button>
    </fieldset>

    <fieldset>
      <legend>Route observation</legend>
      <p class="host__hint">
        Route geometry, authority, costs, and evidence come from the host observer. This forwards an already
        resolved observation; the runtime validates it at the apply tick (tick {{ tick + 1 }}) and keeps the
        audited outcome. expires_at must not precede observed_at.
      </p>
      <label>Route observation (JSON)
        <textarea v-model="route" rows="8" spellcheck="false" :disabled="!canControl"
          placeholder='{"input_id":"…","route_id":"…","from":1,"to":2,"path":[1,2],"duration":1,"costs":[],"fees":[],"status":"open","schema_version":1,"observed_at":0,"expires_at":0,"source":"…","proof":"…"}' />
      </label>
      <button :disabled="!canControl || route.trim() === ''" @click="submitRoute">Queue route observation</button>
    </fieldset>

    <fieldset>
      <legend>Personal travel</legend>
      <p class="host__hint">
        Starting a trip cites a currently open observation from the person's confirmed position. The browser
        never infers movement, arrival or a route. The runtime decides and records the journey.
      </p>
      <label>Travel actor (ID) <input v-model="travelActor" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Travel route ID <input v-model="travelRouteId" type="text" :disabled="!canControl"></label>
      <button :disabled="!canControl || observedRouteId === null" @click="useObservedRoute">Use observed route ID</button>
      <button :disabled="!canControl || !travelValid" @click="startTravel">Start travel</button>
    </fieldset>

    <fieldset>
      <legend>Remote supply contract</legend>
      <p class="host__hint">
        Only create_remote and dispatch_period are requestable here; arrival and local settlement are
        scheduler-owned. Amounts are canonical scaled integers and the contract evidence must match the
        recorded route.
      </p>
      <label>Remote contract input (JSON)
        <textarea v-model="contract" rows="10" spellcheck="false" :disabled="!canControl"
          placeholder='{"input_id":"…","observed_at":0,"source":"host","proof":"…","command":{"kind":"create_remote"}}' />
      </label>
      <button :disabled="!canControl || contract.trim() === ''" @click="submitContract">Queue remote contract input</button>
    </fieldset>

    <fieldset>
      <legend>Robbery</legend>
      <p class="host__hint">
        A living, free person at the place takes up to the amount from an account that is not theirs into one
        that is. The runtime records it with its victim; whether a court tries the robber and orders the money
        returned depends on the scenario's rules.
      </p>
      <label>Robber (person ID) <input v-model="robber" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Account robbed (ID) <input v-model="robFrom" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Robber's account (ID) <input v-model="robTo" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Robbery resource <input v-model="robResource" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Robbery amount, at most <input v-model="robAmount" type="text" inputmode="decimal" :disabled="!canControl"></label>
      <button :disabled="!canControl || !robValid" @click="rob">Queue robbery</button>
    </fieldset>

    <fieldset>
      <legend>Collector of a private recovery profile</legend>
      <p class="host__hint">
        Only the person who holds the collector's role decides. Carrying out, delaying or refusing is recorded;
        a lender whose profile declares it dismisses a collector who withholds for too long.
      </p>
      <label>Recovery profile ID <input v-model="stanceProfile" type="text" :disabled="!canControl"></label>
      <label>Collector (person ID) <input v-model="stanceCollector" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Delay until tick <input v-model="stanceUntil" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <button :disabled="!canControl || !stanceValid" @click="stance('carry_out')">Queue carry out</button>
      <button :disabled="!canControl || !delayValid" @click="stance('delay')">Queue delay</button>
      <button :disabled="!canControl || !stanceValid" @click="stance('refuse')">Queue refusal</button>
    </fieldset>

    <fieldset>
      <legend>Lender loses its credit records</legend>
      <p class="host__hint">
        Burnt books or a destroyed datacenter. The lender then asks only for the loans its declared keepers
        remember, and for those it makes afterwards; the rest are still owed but no longer asked for.
      </p>
      <label>Lender ID <input v-model="lostLender" type="text" :disabled="!canControl"></label>
      <button :disabled="!canControl || lostLender.trim().length === 0" @click="loseRecords()">Queue the loss</button>
    </fieldset>

    <fieldset>
      <legend>Court loses its records</legend>
      <p class="host__hint">
        A sentence still waiting, or a trial under way, stands only while the court's records exist or somebody
        living there, or the creditor, still knows of it. Otherwise it lapses.
      </p>
      <label>Court (organization ID) <input v-model="lostCourt" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <button :disabled="!canControl || !isId(lostCourt)" @click="loseCourtRecords()">Queue the court's loss</button>
    </fieldset>

    <fieldset>
      <legend>Plant an agent</legend>
      <p class="host__hint">
        The person belongs to the organization besides their own from the next tick. In secret, only those who find
        out know of it. Refused for somebody dead or unknown, their own organization, or one they already belong to.
      </p>
      <label>Agent (person ID) <input v-model="agent" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Organization joined besides (ID) <input v-model="agentOrganization" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Loyalty to it, 0 to 100 <input v-model="agentLoyalty" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label><input v-model="agentSecret" type="checkbox" :disabled="!canControl"> In secret</label>
      <button :disabled="!canControl || !isId(agent) || !isId(agentOrganization) || !isLoyalty(agentLoyalty)" @click="plantAgent()">Queue the plant</button>
    </fieldset>

    <fieldset>
      <legend>Destroy a place</legend>
      <p class="host__hint">
        Everybody there dies; people on the road are spared. A court or lender whose members all lived there loses
        its records with them. This cannot be undone in the run.
      </p>
      <label>Location ID <input v-model="destroyed" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <button :disabled="!canControl || !isId(destroyed)" @click="destroyLocation()">Queue the destruction</button>
    </fieldset>

    <fieldset>
      <legend>Leave voluntary servitude</legend>
      <p class="host__hint">
        Somebody who entered servitude for a debt on their own may leave it: the debt grows again from there and
        they are not offered servitude for it again. Nobody leaves a servitude a court ordered.
      </p>
      <label>Person ID <input v-model="leavePerson" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <label>Debt ID <input v-model="leaveDebt" type="text" inputmode="numeric" :disabled="!canControl"></label>
      <button :disabled="!canControl || !leaveValid" @click="leaveServitude()">Queue leaving</button>
      <p class="host__hint">
        A servitude a court ordered can only be fled: the person is out of reach and the debt grows again until
        the table's executor brings them back, if it pursues.
      </p>
      <button :disabled="!canControl || !leaveValid" @click="fleeServitude()">Queue flight</button>
    </fieldset>

    <h3>Accepted commands</h3>
    <p v-if="commands.length === 0">No host command accepted in this instance.</p>
    <ul v-else aria-label="Host commands" class="host__list">
      <li v-for="command in commands" :key="command.requestId" :data-state="command.state">
        <strong>{{ stateLabel(command) }}</strong>
        <span> · {{ command.summary }}</span>
        <span v-if="command.reason"> · {{ command.reason }}</span>
        <span v-if="command.detail"> — {{ command.detail }}</span>
        <code> {{ command.requestId }}</code>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.host { display: grid; gap: 0.8rem; min-width: 0; }
.host > * { min-width: 0; }
fieldset { display: flex; gap: 0.65rem; flex-wrap: wrap; align-items: end; border: 1px solid var(--line); border-radius: var(--radius); padding: 0.8rem; min-width: 0; }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; }
/* A fixed 24rem minimum overflowed a 390 px phone; the field now grows to
   the column and stays usable at every width. */
textarea { width: 100%; min-width: 0; max-width: 40rem; font-family: var(--mono); font-size: 0.8rem; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 0.4rem 0.6rem; }
.host__error { padding: 0.8rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
.host__hint { flex-basis: 100%; margin: 0; color: var(--ink-muted); font-size: 0.85rem; }
.host__list { display: grid; gap: 0.4rem; padding-left: 1.2rem; }
.host__list li[data-state='applied'] { color: var(--teal-300); }
.host__list li[data-state='rejected'] { color: var(--amber-300); }
code { font-size: 0.75rem; }
</style>
