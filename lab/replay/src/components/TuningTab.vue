<script setup lang="ts">
/**
 * Tuning tab: an activity × need grid of compact steppers bounded by the ranges
 * the runtime advertises. A value that differs from its default is highlighted
 * and can be reset per cell; the pending revision is shown as a diff before it is
 * queued. Every change still goes through the audited revision command.
 */
import { computed, ref, watch } from 'vue'

import { hostCommandStateLabel, type HostCommandView } from '../model/hostCommands'
import type { TuningMetadata } from '../model/live'
import {
  readActivityNeedGrid,
  readTuningDiff,
  tuningGridChanged,
} from '../model/tuningGrid'
import { presetDrafts, presetMatchesDrafts, presetOriginLabel, readTuningPresets as readPresets, type TuningPreset } from '../model/tuningPresets'

const props = defineProps<{
  canControl: boolean
  tuning: TuningMetadata | undefined
  commands: readonly HostCommandView[]
  error: string | null
}>()
const emit = defineEmits<{ submit: [changes: Record<string, number>] }>()

const drafts = ref<Record<string, string>>({})
const localError = ref<string | null>(null)

/** Reset drafts only when the applied values really change, not on every poll. */
const signature = computed(() => props.tuning === undefined ? ''
  : `${props.tuning.revision}|${props.tuning.parameters.map((parameter) => `${parameter.name}=${parameter.value}`).join(',')}`)
watch(signature, () => {
  drafts.value = Object.fromEntries(
    (props.tuning?.parameters ?? []).map((parameter) => [parameter.name, String(parameter.value)]),
  )
}, { immediate: true })

const grid = computed(() => readActivityNeedGrid(props.tuning))
const diff = computed(() => readTuningDiff(props.tuning, drafts.value))
const presets = computed(() => readPresets(props.tuning))
const changedCells = computed(() => tuningGridChanged(grid.value))
const tuningCommands = computed(() => props.commands.filter((command) => command.kind === 'tuning'))
const invalid = computed(() => (diff.value.ok ? null : diff.value.error))
const submitDisabled = computed(() => !props.canControl || !diff.value.ok || !diff.value.changed)

function setDraft(name: string, value: string): void {
  drafts.value = { ...drafts.value, [name]: value }
}

function step(name: string, min: number, max: number, delta: number): void {
  const current = Number(drafts.value[name] ?? min)
  const next = Math.min(max, Math.max(min, (Number.isSafeInteger(current) ? current : min) + delta))
  setDraft(name, String(next))
}

/** Per-cell reset back to the runtime's own default for that parameter. */
function resetCell(name: string, defaultValue: number): void {
  setDraft(name, String(defaultValue))
}

function applyPreset(preset: TuningPreset): void {
  drafts.value = presetDrafts(props.tuning, preset)
}

/** Presentation only: marks the preset whose target exactly equals the drafts. */
function presetSelected(preset: TuningPreset): boolean {
  return presetMatchesDrafts(props.tuning, preset, drafts.value)
}

function submit(): void {
  localError.value = null
  const current = diff.value
  if (!current.ok) { localError.value = current.error; return }
  if (!current.changed) { localError.value = 'Change at least one value before queueing a revision'; return }
  emit('submit', Object.fromEntries(current.entries.map((entry) => [entry.name, entry.to])))
}
</script>

<template>
  <section aria-labelledby="tuning-title" class="tuning">
    <h2 id="tuning-title">Scenario tuning · validated revisions</h2>
    <p class="tuning__hint">
      These values and their inclusive ranges come from the runtime. The browser checks shape and
      range only; a queued revision is applied by the runtime at the next step and read back from
      the audit events. Acceptance is not application.
    </p>
    <p v-if="error || localError || invalid" class="tuning__error" role="alert" data-testid="tuning-error">
      {{ error ?? localError ?? invalid }}
    </p>
    <p v-if="tuning" class="tuning__revision mono">
      Tuning metadata schema {{ tuning.schema_version }} · revision {{ tuning.revision }} ·
      {{ changedCells }} cell(s) differ from their default
    </p>
    <p v-else class="tuning__missing">
      Tuning metadata is unavailable. This snapshot predates the additive tuning member, so no
      value is shown and none is assumed to be zero.
    </p>

    <template v-if="grid.known">
      <div v-if="presets.length > 0" class="presets" role="group" aria-label="Validated presets">
        <p class="presets__label">Presets</p>
        <p class="tuning__hint">
          Choosing a preset only drafts its recorded values. Review the pending revision below and
          confirm it by queueing the audited revision; selecting a preset never applies anything.
        </p>
        <ul class="presets__list" role="list">
          <li v-for="preset in presets" :key="preset.id" class="preset" :data-preset="preset.id"
            :data-selected="presetSelected(preset)">
            <div class="preset__head">
              <button type="button" :disabled="!canControl" :aria-pressed="presetSelected(preset)"
                @click="applyPreset(preset)">
                {{ preset.title }}
              </button>
              <span class="preset__origin" :data-origin="preset.origin ?? 'unrecorded'">
                {{ presetOriginLabel(preset.origin) }}
              </span>
              <span v-if="preset.version !== null" class="preset__version mono">v{{ preset.version }}</span>
            </div>
            <p v-if="preset.description.length > 0" class="preset__description">{{ preset.description }}</p>
          </li>
        </ul>
      </div>

      <section class="grid" aria-labelledby="tuning-grid-heading">
        <h3 id="tuning-grid-heading">Activity × need (need points per tick)</h3>
        <p class="tuning__hint">
          Each cell is one audited parameter. A changed cell is marked, and its reset returns it to
          the runtime's recorded default — never to a value this UI invents.
        </p>
        <div class="grid__scroll">
          <table class="grid__table">
            <caption class="visually-hidden">
              Recorded tuning per activity and need, with each cell bounded by its advertised range
            </caption>
            <thead>
              <tr>
                <th scope="col">Activity</th>
                <th v-for="need in grid.needs" :key="need" scope="col">{{ need }}</th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="row in grid.rows" :key="row.activity" :data-activity="row.activity">
                <th scope="row">{{ row.activity }}</th>
                <td v-for="cell in row.cells" :key="cell.name" :data-changed="cell.changed"
                  class="grid__cell">
                  <span class="stepper">
                    <button type="button" aria-label="Decrease {{ cell.name }}"
                      :disabled="!canControl || Number(drafts[cell.name] ?? cell.value) <= cell.min"
                      @click="step(cell.name, cell.min, cell.max, -1)">−</button>
                    <input :value="drafts[cell.name] ?? ''" type="number" :min="cell.min" :max="cell.max"
                      step="1" :disabled="!canControl" :aria-label="cell.name"
                      @input="setDraft(cell.name, ($event.target as HTMLInputElement).value)">
                    <button type="button" aria-label="Increase {{ cell.name }}"
                      :disabled="!canControl || Number(drafts[cell.name] ?? cell.value) >= cell.max"
                      @click="step(cell.name, cell.min, cell.max, 1)">+</button>
                  </span>
                  <button v-if="cell.changed" type="button" class="grid__reset"
                    :aria-label="`Reset ${cell.name} to its default ${cell.default}`"
                    :disabled="!canControl" @click="resetCell(cell.name, cell.default)">↺</button>
                  <span class="grid__range mono">{{ cell.min }}–{{ cell.max }}</span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>

      <section v-if="grid.baseDecay.length > 0" class="grid" aria-labelledby="tuning-base-heading">
        <h3 id="tuning-base-heading">Base decay (need points per tick)</h3>
        <ul class="base" role="list">
          <li v-for="cell in grid.baseDecay" :key="cell.name" :data-changed="cell.changed">
            <label>
              <span>{{ cell.need }}</span>
              <span class="stepper">
                <button type="button" :aria-label="`Decrease ${cell.name}`"
                  :disabled="!canControl || Number(drafts[cell.name] ?? cell.value) <= cell.min"
                  @click="step(cell.name, cell.min, cell.max, -1)">−</button>
                <input :value="drafts[cell.name] ?? ''" type="number" :min="cell.min" :max="cell.max"
                  step="1" :disabled="!canControl" :aria-label="cell.name"
                  @input="setDraft(cell.name, ($event.target as HTMLInputElement).value)">
                <button type="button" :aria-label="`Increase ${cell.name}`"
                  :disabled="!canControl || Number(drafts[cell.name] ?? cell.value) >= cell.max"
                  @click="step(cell.name, cell.min, cell.max, 1)">+</button>
              </span>
              <small>{{ cell.min }}–{{ cell.max }} · default {{ cell.default }}</small>
            </label>
            <button v-if="cell.changed" type="button" class="grid__reset"
              :aria-label="`Reset ${cell.name} to its default ${cell.default}`"
              :disabled="!canControl" @click="resetCell(cell.name, cell.default)">↺</button>
          </li>
        </ul>
      </section>

      <section v-if="grid.unmappedParameters.length > 0" class="unmapped"
        aria-labelledby="tuning-unmapped-heading">
        <h3 id="tuning-unmapped-heading">Other advertised parameters</h3>
        <p class="tuning__hint">
          The runtime advertises these but this grid does not place them; they stay editable here
          rather than being dropped.
        </p>
        <label v-for="parameter in grid.unmappedParameters" :key="parameter.name">
          <span>{{ parameter.name }}</span>
          <input :value="drafts[parameter.name] ?? ''" type="number" :min="parameter.min"
            :max="parameter.max" step="1" :disabled="!canControl"
            @input="setDraft(parameter.name, ($event.target as HTMLInputElement).value)">
        </label>
      </section>

      <section v-if="diff.ok && diff.changed" class="pending" aria-labelledby="tuning-pending-heading">
        <h3 id="tuning-pending-heading">Pending revision {{ diff.revision }} (not yet queued)</h3>
        <table class="pending__table">
          <caption class="visually-hidden">Pending tuning diff, applied value to drafted value</caption>
          <thead>
            <tr><th scope="col">Parameter</th><th scope="col">Applied</th><th scope="col">Drafted</th></tr>
          </thead>
          <tbody>
            <tr v-for="entry in diff.entries" :key="entry.name" :data-diff="entry.name">
              <th scope="row" class="mono">{{ entry.name }}</th>
              <td class="mono">{{ entry.from }}</td>
              <td class="mono">{{ entry.to }}</td>
            </tr>
          </tbody>
        </table>
      </section>

      <button :disabled="submitDisabled" @click="submit">
        {{ tuning ? `Queue tuning revision ${tuning.revision + 1}` : 'Queue tuning revision' }}
      </button>
    </template>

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
.tuning { display: grid; gap: 0.8rem; min-width: 0; }
.tuning > * { min-width: 0; }
h2 { font-size: 0.8rem; letter-spacing: 0.12em; text-transform: uppercase; color: var(--teal-300); }
h3 { font-size: 0.76rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-soft); }
.tuning__hint, small { color: var(--ink-muted); font-size: 0.76rem; }
.tuning__error { padding: 0.7rem; border: 1px solid var(--amber-400); color: var(--amber-300); }
.tuning__revision { font-size: 0.78rem; color: var(--ink-soft); }
.tuning__missing { font-size: 0.8rem; color: var(--state-unknown); }
.presets { display: grid; gap: 0.35rem; }
.presets__label { margin: 0; font-size: 0.7rem; letter-spacing: 0.06em; text-transform: uppercase; color: var(--ink-muted); }
.presets__list { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.35rem;
  grid-template-columns: repeat(auto-fill, minmax(15rem, 1fr)); }
.preset { display: grid; gap: 0.2rem; padding: 0.4rem; border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm); min-width: 0; }
.preset[data-selected='true'] { border-color: var(--teal-400);
  background: color-mix(in srgb, var(--teal-300) 10%, transparent); }
.preset__head { display: flex; flex-wrap: wrap; align-items: center; gap: 0.4rem; }
.preset__origin { font-size: 0.64rem; letter-spacing: 0.04em; text-transform: uppercase;
  padding: 0.05rem 0.35rem; border: 1px solid var(--line); border-radius: 999px;
  color: var(--ink-soft); }
.preset__origin[data-origin='laboratory-draft'] { border-color: var(--amber-400); color: var(--amber-300); }
.preset__origin[data-origin='built-in'] { border-color: var(--teal-400); color: var(--teal-300); }
.preset__version { font-size: 0.66rem; color: var(--ink-muted); }
.preset__description { margin: 0; font-size: 0.72rem; color: var(--ink-muted); }
.grid, .unmapped, .pending { display: grid; gap: 0.4rem; min-width: 0; }
/* Grid children default to min-width:auto: without this the activity × need
   table would widen the page instead of scrolling inside its own box. */
.grid > *, .pending > *, .unmapped > * { min-width: 0; }
.grid__scroll {
  overflow-x: auto;
  min-width: 0;
  border: 1px solid var(--line);
  border-radius: var(--radius);
}
.grid__table { width: 100%; min-width: 46rem; border-collapse: collapse; font-size: 0.76rem; }
.grid__table th, .grid__table td { border: 1px solid var(--line-soft); padding: 0.2rem 0.3rem; text-align: left; }
.grid__table thead th { font-size: 0.64rem; letter-spacing: 0.04em; text-transform: uppercase; color: var(--ink-muted); }
.grid__table tbody th { color: var(--ink-soft); white-space: nowrap; }
.grid__cell { min-width: 7.5rem; }
.grid__cell[data-changed='true'], .base li[data-changed='true'] { background: color-mix(in srgb, var(--state-unknown) 12%, transparent); }
.stepper { display: inline-flex; align-items: stretch; }
.stepper input { width: 3rem; text-align: center; border-radius: 0; }
.stepper button { padding-inline: 0.35rem; }
.grid__range { display: block; font-size: 0.62rem; color: var(--ink-muted); }
.grid__reset { padding-inline: 0.3rem; margin-left: 0.2rem; }
.base { list-style: none; margin: 0; padding: 0; display: grid; gap: 0.3rem;
  grid-template-columns: repeat(auto-fill, minmax(11rem, 1fr)); }
.base li { display: flex; gap: 0.3rem; align-items: end; padding: 0.25rem; border: 1px solid var(--line-soft); border-radius: var(--radius-sm); }
.base label { display: grid; gap: 0.15rem; font-size: 0.76rem; }
.unmapped label { display: inline-flex; flex-direction: column; gap: 0.2rem; font-size: 0.76rem; }
.pending__table { border-collapse: collapse; font-size: 0.76rem; }
.pending__table th, .pending__table td { border-bottom: 1px solid var(--line-soft); padding: 0.2rem 0.5rem; text-align: left; }
.pending__table thead th { font-size: 0.64rem; text-transform: uppercase; color: var(--ink-muted); }
.tuning__list { display: grid; gap: 0.35rem; padding-left: 1.2rem; }
.tuning__list li[data-state='applied'] { color: var(--ok-400); }
.tuning__list li[data-state='rejected'] { color: var(--amber-300); }
code { font-size: 0.72rem; }
button, input { font: inherit; color: var(--ink); background: var(--navy-750); border: 1px solid var(--line);
  border-radius: var(--radius-sm); padding: 0.25rem 0.45rem; }
button { cursor: pointer; }
button:disabled { cursor: not-allowed; opacity: 0.5; }
</style>
