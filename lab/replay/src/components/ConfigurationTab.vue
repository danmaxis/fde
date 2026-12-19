<script setup lang="ts">
/**
 * Configuration tab: one draft per runtime-described section (travel, planner,
 * prices). Every pointer, type, bound and choice comes from the snapshot's
 * `scenario.configuration.metadata`; the browser only drafts values and queues
 * the next audited revision. Acceptance is not application, and the runtime
 * decides whether a revision is valid at its next step.
 */
import { computed, ref, watch } from 'vue'

import type { ConfigurationRevisionPayload } from '../model/hostCommands'
import { hostCommandStateLabel, isConfigurationCommandKind, type HostCommandView } from '../model/hostCommands'
import type { ConfigurationSection, LiveConfiguration } from '../model/live'
import {
  configurationSignature,
  formatParameterValue,
  initialDraftTexts,
  parameterBoundsText,
  readConfigurationDraft,
  readPriceMultipliers,
  revisionPayload,
  sectionConfiguration,
  type ConfigurationDraft,
  type DraftParameter,
} from '../model/configuration'

const props = defineProps<{
  canControl: boolean
  configuration: LiveConfiguration | undefined
  commands: readonly HostCommandView[]
  error: string | null
}>()
const emit = defineEmits<{ submit: [payload: ConfigurationRevisionPayload] }>()

const drafts = ref<Record<string, Record<string, string>>>({})
const localError = ref<string | null>(null)

const sections = computed(() => props.configuration?.metadata.sections ?? [])

/** Rebase only when the runtime's revision or live values change, not on every poll. */
const signature = computed(() => configurationSignature(sections.value))
watch(signature, () => {
  drafts.value = Object.fromEntries(
    sections.value.map((section) => [section.id, initialDraftTexts(section)]),
  )
}, { immediate: true })

interface DisplayGroup {
  readonly group: string
  readonly parameters: readonly DraftParameter[]
}
interface SectionView {
  readonly section: ConfigurationSection
  readonly draft: ConfigurationDraft
  readonly groups: readonly DisplayGroup[]
  readonly multipliers: readonly { readonly market: string, readonly multiplier: number }[]
}

const views = computed<readonly SectionView[]>(() => sections.value.map((section) => {
  const draft = readConfigurationDraft(section, drafts.value[section.id] ?? initialDraftTexts(section))
  const groups: { group: string, parameters: DraftParameter[] }[] = []
  for (const parameter of draft.parameters) {
    const group = groups.find((candidate) => candidate.group === parameter.parameter.group)
    if (group === undefined) groups.push({ group: parameter.parameter.group, parameters: [parameter] })
    else group.parameters.push(parameter)
  }
  return {
    section,
    draft,
    groups,
    multipliers: props.configuration === undefined
      ? []
      : readPriceMultipliers(props.configuration, section),
  }
}))

const revisions = computed(() => props.commands.filter((command) => isConfigurationCommandKind(command.kind)))

const canSubmit = (view: SectionView): boolean =>
  props.canControl && view.draft.valid && view.draft.changed.length > 0

function fieldId(section: ConfigurationSection, pointer: string): string {
  return `configuration-${section.id}-${pointer.replace(/[^A-Za-z0-9_-]+/g, '-')}`
}

function setDraft(sectionId: string, pointer: string, text: string): void {
  drafts.value = {
    ...drafts.value,
    [sectionId]: { ...(drafts.value[sectionId] ?? {}), [pointer]: text },
  }
}

function discard(section: ConfigurationSection): void {
  localError.value = null
  drafts.value = { ...drafts.value, [section.id]: initialDraftTexts(section) }
}

function submit(section: ConfigurationSection, draft: ConfigurationDraft): void {
  localError.value = null
  if (draft.changed.length === 0) {
    localError.value = 'Change at least one value before queueing a revision'
    return
  }
  if (props.configuration === undefined) {
    localError.value = `Configuration ${section.id} is unavailable`
    return
  }
  const result = revisionPayload(section, sectionConfiguration(props.configuration, section), draft)
  if (!result.ok) { localError.value = result.error; return }
  emit('submit', result.payload)
}
</script>

<template>
  <section aria-labelledby="configuration-title" class="config">
    <h2 id="configuration-title">Scenario configuration · audited revisions</h2>
    <p class="config__hint">
      Every pointer, type, bound and choice below comes from the runtime. The browser checks only
      the advertised shape; a queued revision is applied or rejected by the runtime at its next
      step and read back from the audit events. Acceptance is not application.
    </p>
    <p v-if="error || localError" class="config__error" role="alert" data-testid="configuration-error">
      {{ error ?? localError }}
    </p>
    <p v-if="configuration === undefined" class="config__missing">
      Configuration metadata is unavailable. This snapshot predates the additive configuration
      member, so no value is shown and none is assumed to be zero.
    </p>

    <template v-else>
      <article v-for="view in views" :key="view.section.id" class="config__section"
        :data-section="view.section.id" :data-declared="view.section.declared">
        <h3>{{ view.section.id }} · revision {{ view.section.revision }}</h3>
        <p v-if="!view.section.declared" class="config__undeclared">
          This run did not declare {{ view.section.id }}; no value is shown and none is assumed to
          be zero. A run cannot adopt a configuration it did not declare.
        </p>

        <template v-else>
          <fieldset v-for="group in view.groups" :key="group.group" class="config__group"
            :data-group="group.group">
            <legend>{{ group.group }}</legend>
            <div v-for="entry in group.parameters" :key="entry.parameter.pointer"
              class="config__parameter" :data-parameter="entry.parameter.pointer"
              :data-invalid="entry.error !== null" :data-changed="entry.changed">
              <label :for="fieldId(view.section, entry.parameter.pointer)">
                <span class="config__pointer mono">{{ entry.parameter.pointer }}</span>

                <input v-if="entry.parameter.type === 'integer'"
                  :id="fieldId(view.section, entry.parameter.pointer)" type="number" step="1"
                  :min="entry.parameter.min" :max="entry.parameter.max" :value="entry.text"
                  :disabled="!canControl" :aria-label="entry.parameter.pointer"
                  :aria-invalid="entry.error !== null"
                  @input="setDraft(view.section.id, entry.parameter.pointer, ($event.target as HTMLInputElement).value)">

                <input v-else-if="entry.parameter.type === 'quantity'"
                  :id="fieldId(view.section, entry.parameter.pointer)" type="text" inputmode="decimal"
                  :value="entry.text" :disabled="!canControl"
                  :aria-label="entry.parameter.pointer" :aria-invalid="entry.error !== null"
                  @input="setDraft(view.section.id, entry.parameter.pointer, ($event.target as HTMLInputElement).value)">

                <input v-else-if="entry.parameter.type === 'boolean'"
                  :id="fieldId(view.section, entry.parameter.pointer)" type="checkbox"
                  :checked="entry.text === 'true'" :disabled="!canControl"
                  :aria-label="entry.parameter.pointer" :aria-invalid="entry.error !== null"
                  @change="setDraft(view.section.id, entry.parameter.pointer, ($event.target as HTMLInputElement).checked ? 'true' : 'false')">

                <select v-else :id="fieldId(view.section, entry.parameter.pointer)"
                  :value="entry.text" :disabled="!canControl"
                  :aria-label="entry.parameter.pointer" :aria-invalid="entry.error !== null"
                  @change="setDraft(view.section.id, entry.parameter.pointer, ($event.target as HTMLSelectElement).value)">
                  <option v-for="choice in entry.parameter.choices ?? []" :key="choice" :value="choice">
                    {{ choice }}
                  </option>
                </select>
              </label>
              <small class="config__meta">
                <span v-if="entry.parameter.unit">{{ entry.parameter.unit }}</span>
                <span v-if="parameterBoundsText(entry.parameter)"> · {{ parameterBoundsText(entry.parameter) }}</span>
                <span v-if="entry.parameter.default !== undefined"> · default {{
                  formatParameterValue(entry.parameter, entry.parameter.default) }}</span>
                <span v-else> · default not recorded</span>
              </small>
              <p v-if="entry.error" class="config__invalid" role="alert">{{ entry.error }}</p>
            </div>
          </fieldset>

          <section v-if="view.multipliers.length > 0" class="config__multipliers"
            :data-section-multipliers="view.section.id">
            <h4>Market prices · current multiplier</h4>
            <p class="config__hint">A market with no entry is at its base price (100 %).</p>
            <ul role="list">
              <li v-for="row in view.multipliers" :key="row.market" :data-market="row.market">
                {{ row.market }} · {{ row.multiplier }} %
              </li>
            </ul>
          </section>

          <section v-if="view.section.rules.length > 0" class="config__rules">
            <h4>Rules the runtime still decides</h4>
            <ul role="list">
              <li v-for="rule in view.section.rules" :key="rule">{{ rule }}</li>
            </ul>
          </section>

          <section v-if="view.draft.changed.length > 0" class="config__pending">
            <h4>Pending revision {{ view.section.revision + 1 }} (not yet queued)</h4>
            <table>
              <caption class="visually-hidden">Pending configuration diff, live value to drafted value</caption>
              <thead>
                <tr><th scope="col">Parameter</th><th scope="col">Live</th><th scope="col">Drafted</th></tr>
              </thead>
              <tbody>
                <tr v-for="entry in view.draft.changed" :key="entry.parameter.pointer"
                  :data-diff="entry.parameter.pointer">
                  <th scope="row" class="mono">{{ entry.parameter.pointer }}</th>
                  <td class="mono">{{ formatParameterValue(entry.parameter, entry.before) }}</td>
                  <td class="mono">{{ entry.after === null ? '—' : formatParameterValue(entry.parameter, entry.after) }}</td>
                </tr>
              </tbody>
            </table>
          </section>

          <div class="config__actions">
            <button type="button" :disabled="!canControl || view.draft.changed.length === 0"
              @click="discard(view.section)">Discard</button>
            <button type="button" :disabled="!canSubmit(view)"
              @click="submit(view.section, view.draft)">
              Queue revision {{ view.section.revision + 1 }}
            </button>
          </div>
        </template>
      </article>

      <h3>Configuration revisions</h3>
      <p v-if="revisions.length === 0">No configuration revision accepted in this instance.</p>
      <ul v-else aria-label="Configuration revisions" class="config__list">
        <li v-for="command in revisions" :key="command.requestId" :data-state="command.state">
          <strong>{{ hostCommandStateLabel(command) }}</strong>
          <span> · {{ command.summary }}</span>
          <span v-if="command.reason"> · {{ command.reason }}</span>
          <span v-if="command.detail"> — {{ command.detail }}</span>
          <code> {{ command.requestId }}</code>
        </li>
      </ul>
    </template>
  </section>
</template>

<style scoped>
.config { display: grid; gap: 0.8rem; min-width: 0; }
.config > * { min-width: 0; }
h2 { font-size: 0.8rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
h3 { font-size: 0.76rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-soft); }
h4 { font-size: 0.72rem; letter-spacing: 0.05em; text-transform: uppercase; color: var(--ink-muted); margin: 0; }
.config__hint, small { color: var(--ink-muted); font-size: 0.76rem; }
.config__error { padding: 0.7rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
.config__missing { font-size: 0.8rem; color: var(--state-unknown); }
.config__section { display: grid; gap: 0.5rem; padding: 0.5rem; border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm); min-width: 0; }
.config__section > * { min-width: 0; }
.config__undeclared { margin: 0; font-size: 0.78rem; color: var(--state-unknown); }
.config__group { display: grid; gap: 0.35rem; border: 1px solid var(--line); border-radius: var(--radius-sm);
  padding: 0.4rem 0.55rem; min-width: 0; }
.config__group legend { font-size: 0.68rem; letter-spacing: 0.05em; text-transform: uppercase;
  color: var(--ink-muted); padding-inline: 0.25rem; }
.config__parameter { display: flex; flex-wrap: wrap; align-items: center; gap: 0.35rem 0.6rem;
  padding: 0.2rem 0; border-top: 1px solid var(--line-soft); }
.config__parameter:first-of-type { border-top: 0; }
.config__parameter[data-invalid='true'] { background: color-mix(in srgb, var(--amber-400) 10%, transparent); }
.config__parameter[data-changed='true'] { background: color-mix(in srgb, var(--state-unknown) 12%, transparent); }
.config__parameter label { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 0.4rem;
  font-size: 0.76rem; min-width: 0; }
.config__pointer { color: var(--ink-soft); font-size: 0.72rem; }
.config__parameter input[type='number'], .config__parameter input[type='text'] { width: 6.5rem; }
.config__parameter input[type='checkbox'] { inline-size: 1rem; block-size: 1rem; }
.config__meta { display: block; width: 100%; }
.config__invalid { flex-basis: 100%; margin: 0; color: var(--amber-300); font-size: 0.74rem; }
.config__multipliers ul, .config__rules ul, .config__list { display: grid; gap: 0.25rem; margin: 0;
  padding-left: 1.2rem; font-size: 0.76rem; }
.config__multipliers li[data-market] { font-family: var(--mono); }
.config__pending { display: grid; gap: 0.35rem; min-width: 0; }
.config__pending table { border-collapse: collapse; font-size: 0.74rem; min-width: 0; }
.config__pending th, .config__pending td { border-bottom: 1px solid var(--line-soft); padding: 0.2rem 0.5rem;
  text-align: left; }
.config__pending thead th { font-size: 0.64rem; text-transform: uppercase; color: var(--ink-muted); }
.config__actions { display: flex; flex-wrap: wrap; gap: 0.4rem; }
.config__list li[data-state='applied'] { color: var(--ok-400); }
.config__list li[data-state='rejected'] { color: var(--amber-300); }
code { font-size: 0.72rem; }
button, input, select { font: inherit; color: var(--ink); background: var(--navy-750);
  border: 1px solid var(--line); border-radius: var(--radius-sm); padding: 0.25rem 0.45rem; }
button { cursor: pointer; }
button:disabled { cursor: not-allowed; opacity: 0.5; }
</style>
