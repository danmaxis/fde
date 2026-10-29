<script setup lang="ts">
import { computed, ref, watch } from 'vue'

import { hostCommandStateLabel, type HostCommandView } from '../model/hostCommands'
import type { TuningMetadata, TuningParameter } from '../model/live'
import { collectTuningChanges } from '../model/tuning'

/**
 * Tuning consumer. The runtime advertises every tunable name, its inclusive
 * range and the audited revision; this panel only edits those values. Shape and
 * range checks are local, but whether a revision is accepted or applied is read
 * back from the runtime's audit events (resolved by the parent).
 */
const props = defineProps<{
  canControl: boolean
  tuning: TuningMetadata | undefined
  commands: readonly HostCommandView[]
  error: string | null
}>()
const emit = defineEmits<{ submit: [changes: Record<string, number>] }>()

const drafts = ref<Record<string, string>>({})
const localError = ref<string | null>(null)

/**
 * Reset drafts only when the applied values or revision really changed, not on
 * every background resnapshot, so an in-progress edit is not wiped by polling.
 */
const signature = computed(() => props.tuning === undefined ? ''
  : `${props.tuning.revision}|${props.tuning.parameters.map((parameter) => `${parameter.name}=${parameter.value}`).join(',')}`)
watch(signature, () => {
  drafts.value = Object.fromEntries(
    (props.tuning?.parameters ?? []).map((parameter) => [parameter.name, String(parameter.value)]),
  )
}, { immediate: true })

const outcome = computed(() => props.tuning === undefined ? null : collectTuningChanges(props.tuning, drafts.value))
const invalid = computed(() => {
  const result = outcome.value
  return result !== null && !result.ok ? result.error : null
})
const pending = computed<Record<string, number>>(() => {
  const result = outcome.value
  return result !== null && result.ok ? result.changes : {}
})
const changed = computed(() => Object.keys(pending.value).length)
const submitDisabled = computed(() => {
  const result = outcome.value
  return !props.canControl || result === null || !result.ok || changed.value === 0
})
const groups = computed(() => {
  const groups = new Map<string, TuningParameter[]>()
  for (const parameter of props.tuning?.parameters ?? []) {
    const list = groups.get(parameter.group) ?? []
    list.push(parameter)
    groups.set(parameter.group, list)
  }
  return [...groups.entries()]
})
const tuningCommands = computed(() => props.commands.filter((command) => command.kind === 'tuning'))

function setDraft(name: string, event: Event): void {
  const target = event.target
  if (target instanceof HTMLInputElement) drafts.value = { ...drafts.value, [name]: target.value }
}

function submit(): void {
  localError.value = null
  const result = outcome.value
  if (result === null || !result.ok) {
    localError.value = result?.error ?? 'Tuning metadata is unavailable'
    return
  }
  if (changed.value === 0) {
    localError.value = 'Change at least one value before queueing a revision'
    return
  }
  emit('submit', pending.value)
}
</script>

<template>
  <section aria-labelledby="tuning-title" class="tuning">
    <h2 id="tuning-title">Scenario tuning · validated revisions</h2>
    <p>
      These values and their inclusive ranges come from the runtime. The browser checks shape and range only;
      a queued revision is applied by the runtime at the next step and is read back from the audit events.
      Acceptance is not application.
    </p>
    <p v-if="error || localError || invalid" class="tuning__error" role="alert" data-testid="tuning-error">
      {{ error ?? localError ?? invalid }}
    </p>
    <p v-if="tuning" class="tuning__revision">
      Tuning metadata schema {{ tuning.schema_version }} · revision {{ tuning.revision }}
    </p>
    <fieldset v-for="[group, parameters] in groups" :key="group">
      <legend>{{ group }}</legend>
      <div class="tuning__grid">
        <label v-for="parameter in parameters" :key="parameter.name">
          <span>{{ parameter.name }}</span>
          <input :value="drafts[parameter.name] ?? ''" type="number" :min="parameter.min"
            :max="parameter.max" step="1" :disabled="!canControl" @input="setDraft(parameter.name, $event)">
          <small>{{ parameter.min }}–{{ parameter.max }} {{ parameter.unit }} · current {{ parameter.value }} · default {{ parameter.default }}</small>
        </label>
      </div>
    </fieldset>
    <p v-if="!tuning">
      Tuning metadata is unavailable. This snapshot predates the additive tuning member, so no value is shown
      and none is assumed to be zero.
    </p>
    <button :disabled="submitDisabled" @click="submit">
      {{ tuning ? `Queue tuning revision ${tuning.revision + 1}` : 'Queue tuning revision' }}
    </button>

    <h3>Tuning revisions</h3>
    <p v-if="tuningCommands.length === 0">No tuning change accepted in this instance.</p>
    <ul v-else aria-label="Tuning changes" class="tuning__list">
      <li v-for="command in tuningCommands" :key="command.requestId" :data-state="command.state">
        <strong>{{ hostCommandStateLabel(command) }}</strong>
        <span> · {{ command.summary }}</span>
        <span v-if="command.reason"> · {{ command.reason }}</span>
        <span v-if="command.detail"> — {{ command.detail }}</span>
        <code> {{ command.requestId }}</code>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.tuning { display: grid; gap: 0.8rem; }
fieldset { display: grid; gap: 0.65rem; border: 1px solid var(--line); border-radius: var(--radius); padding: 0.8rem; }
.tuning__grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(16rem, 1fr)); gap: 0.6rem; }
label { display: inline-flex; flex-direction: column; gap: 0.25rem; }
small { color: var(--ink-muted, var(--ink)); font-size: 0.72rem; }
.tuning__revision { font-family: var(--mono); font-size: 0.8rem; }
.tuning__error { padding: 0.8rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
.tuning__list { display: grid; gap: 0.4rem; padding-left: 1.2rem; }
.tuning__list li[data-state='applied'] { color: var(--teal-300); }
.tuning__list li[data-state='rejected'] { color: var(--amber-300); }
code { font-size: 0.75rem; }
</style>
