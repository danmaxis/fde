<script setup lang="ts">
import { computed, ref } from 'vue'

import {
  injectPayload, justicePayload, parseJusticeInput, statusPayload,
  type HostCommandView, type HostPayload, type StatusChange,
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

const STATE_LABEL: Record<HostCommandView['state'], string> = {
  accepted: 'Accepted — awaiting runtime audit',
  applied: 'Applied by runtime',
  rejected: 'Rejected by runtime',
}
const stateLabel = (command: HostCommandView) =>
  command.tick === null ? STATE_LABEL[command.state] : `${STATE_LABEL[command.state]} at tick ${command.tick}`
</script>

<template>
  <section aria-labelledby="host-title" class="host">
    <h2 id="host-title">Host commands · audited requests</h2>
    <p>
      These controls ask the server to enqueue a command. Acceptance is not execution: a command is applied or
      refused by the runtime at the next step, and that audit event is what changes the state shown below.
      Observation time is the next tick (tick {{ tick + 1 }}).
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
.host { display: grid; gap: 0.8rem; }
fieldset { display: flex; gap: 0.65rem; flex-wrap: wrap; align-items: end; border: 1px solid var(--line); border-radius: var(--radius); padding: 0.8rem; }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; }
textarea { min-width: 24rem; font-family: var(--mono); font-size: 0.8rem; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 0.4rem 0.6rem; }
.host__error { padding: 0.8rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
.host__list { display: grid; gap: 0.4rem; padding-left: 1.2rem; }
.host__list li[data-state='applied'] { color: var(--teal-300); }
.host__list li[data-state='rejected'] { color: var(--amber-300); }
code { font-size: 0.75rem; }
</style>
