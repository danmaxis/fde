<script setup lang="ts">
/**
 * Sticky live top bar: scenario, tick (and day/hour only when the snapshot
 * exposes them), run state, speed, transport health and the playback controls.
 * Presentation only: every button emits an intent the parent submits through
 * the existing audited client.
 */
import { computed } from 'vue'

import {
  CALENDAR_NOT_RECORDED,
  clockSuffix,
  readClock,
  timeText,
  type ClockPosition,
} from '../model/calendar'
import { connectionText, playLabel, type LiveTopBarView } from '../model/liveChrome'
import { MAX_STEP, MIN_STEP, STEP_PRESETS, clampStep } from '../model/playback'

const props = defineProps<{
  view: LiveTopBarView
  /**
   * The snapshot's `scenario` projection. Only a calendar the calendar model
   * validates is read; a missing one is "not recorded", never 24 hours.
   */
  scenario?: unknown
  /** Shared tick cursor; null means no tick is selected. */
  cursorTick?: number | null
  /**
   * The same returned-window boundary notice the tab counts show. When the
   * cursor predates the oldest returned event the chip shows this instead of a
   * tick the snapshot cannot vouch for.
   */
  cursorNotice?: string | null
}>()
const emit = defineEmits<{
  toggle: []
  /** Submit the pending step count now. */
  step: [ticks: number]
  /** Change the pending count without submitting anything. */
  'update:step': [ticks: number]
  speed: [ticksPerSecond: number]
  /** Set or clear the presentation-only tick cursor. */
  'select-tick': [tick: number | null]
}>()

const transport = computed(() => connectionText(props.view))
const stepValue = computed(() => clampStep(props.view.step))

/**
 * Day and hour for the current tick. A validated snapshot calendar wins; the
 * `view.day`/`view.hour` pair stays as a presentation override for callers that
 * already resolved the clock. With neither, the bar says "calendar not recorded"
 * rather than guessing a day length.
 */
const clock = computed<ClockPosition | null>(() => {
  const recorded = readClock(props.scenario, props.view.tick)
  if (recorded !== null) return recorded
  if (props.view.day !== null && props.view.hour !== null) {
    return { day: props.view.day, hour: props.view.hour, tick_in_hour: 0 }
  }
  return null
})

/** The cursor chip carries the same clock for the selected tick, or the notice. */
const cursorClock = computed(() =>
  props.cursorTick === null || props.cursorTick === undefined
    ? ''
    : clockSuffix(props.scenario, props.cursorTick))
/**
 * Presets are immediate step actions with a fixed size, so they read the way an
 * operator expects a "+10 ticks" button to read. The stepper stages a custom
 * count that the "+N ticks" button submits.
 */
const presets = computed(() => STEP_PRESETS.map((delta) => ({ delta, allowed: delta <= MAX_STEP })))
const blocked = computed(() => !props.view.canControl || props.view.pending)

/** Editing the count only stages it; nothing is submitted until Step is pressed. */
function setStep(next: number): void {
  emit('update:step', clampStep(next))
}

function setSpeed(event: Event): void {
  const target = event.target
  if (target instanceof HTMLInputElement) emit('speed', clampStep(Number(target.value)))
}
</script>

<template>
  <header class="topbar" role="banner" aria-label="Live simulation status">
    <div class="topbar__identity">
      <p class="topbar__scenario">{{ view.scenarioTitle }}</p>
      <p class="topbar__tick">
        <span class="topbar__label">Tick</span>
        <strong class="mono">{{ view.tick }}</strong>
        <template v-if="clock">
          <span class="topbar__label">Day</span><strong class="mono">{{ clock.day }}</strong>
          <span class="topbar__sep" aria-hidden="true">·</span>
          <strong class="mono" :title="`Hour ${timeText(clock)}`">{{ timeText(clock) }}</strong>
          <span v-if="clock.tick_in_hour > 0" class="topbar__label">
            +{{ clock.tick_in_hour }} tick{{ clock.tick_in_hour === 1 ? '' : 's' }} into the hour
          </span>
        </template>
        <span v-else class="topbar__label topbar__unknown">{{ CALENDAR_NOT_RECORDED }}</span>
        <span class="topbar__state" :data-running="view.running">
          {{ view.running ? 'Running' : 'Paused' }}
        </span>
        <span class="topbar__label">v{{ view.stateVersion }}</span>
      </p>
      <p class="topbar__cursor" aria-live="polite">
        <template v-if="cursorTick !== null && cursorTick !== undefined">
          <span v-if="cursorNotice" class="topbar__label topbar__cursor-notice">
            {{ cursorNotice }}
          </span>
          <span v-else class="topbar__label">Cursor: tick {{ cursorTick }}{{ cursorClock }}</span>
          <button type="button" class="topbar__cursor-clear" @click="emit('select-tick', null)">
            Clear cursor
          </button>
        </template>
        <span v-else class="topbar__label">No tick selected</span>
      </p>
      <p class="topbar__transport" :data-stale="view.stale" role="status">{{ transport }}</p>
      <p v-if="view.stale" class="topbar__stale">Retained snapshot — stale until resynchronized.</p>
    </div>

    <div class="topbar__controls">
      <div class="cluster" role="group" aria-label="Playback">
        <button type="button" class="topbar__play" :disabled="blocked" @click="emit('toggle')">
          {{ playLabel(view.running) }}
        </button>
        <button type="button" :disabled="blocked || view.running" @click="emit('step', 1)">+1 tick</button>
      </div>

      <div class="cluster" role="group" aria-label="Step size">
        <div class="topbar__field">
          <label for="step-ticks" class="topbar__label">Ticks (1–100)</label>
          <span class="stepper">
            <button type="button" aria-label="Decrease step ticks"
              :disabled="blocked || view.running || stepValue <= MIN_STEP"
              @click="setStep(stepValue - 1)">−</button>
            <input id="step-ticks" :value="stepValue" type="number" :min="MIN_STEP" :max="MAX_STEP" step="1"
              :disabled="blocked"
              @input="setStep(Number(($event.target as HTMLInputElement).value))">
            <button type="button" aria-label="Increase step ticks"
              :disabled="blocked || view.running || stepValue >= MAX_STEP"
              @click="setStep(stepValue + 1)">+</button>
          </span>
        </div>
        <button v-for="preset in presets" :key="preset.delta" type="button" class="preset"
          :title="`Advance ${preset.delta} ticks now`" :disabled="blocked || view.running || !preset.allowed"
          @click="emit('step', preset.delta)">+{{ preset.delta }} ticks</button>
        <!-- The primary step keeps its documented accessible name; the resolved
             count is shown beside it so the name never has to change. -->
        <button type="button" :disabled="blocked || view.running" @click="emit('step', stepValue)">+N ticks</button>
        <span class="topbar__resolved mono">→ {{ stepValue }} ticks</span>
      </div>

      <label class="topbar__field topbar__speed" for="speed-range">
        <span class="topbar__label">Speed</span>
        <input id="speed-range" type="range" :min="MIN_STEP" :max="20" step="1" :value="view.speed"
          aria-label="Speed (ticks per second)" :disabled="blocked" @change="setSpeed">
        <span class="mono topbar__speedvalue">{{ view.speed }} ticks/s</span>
      </label>
    </div>
  </header>
</template>

<style scoped>
.topbar {
  position: sticky;
  top: 0;
  z-index: 40;
  display: flex;
  flex-wrap: wrap;
  gap: 0.6rem 1.4rem;
  align-items: center;
  justify-content: space-between;
  padding: 0.6rem clamp(0.6rem, 1.6vw, 1.1rem);
  background: color-mix(in srgb, var(--navy-850) 92%, transparent);
  backdrop-filter: blur(6px);
  border-bottom: 1px solid var(--line);
}

.topbar__identity {
  display: grid;
  gap: 0.1rem;
  min-width: 0;
}

.topbar__scenario {
  font-weight: 640;
  letter-spacing: 0.01em;
}

.topbar__tick {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem 0.5rem;
  font-size: 0.86rem;
}

.topbar__label {
  font-size: 0.66rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.topbar__state {
  padding: 0 0.4rem;
  border-radius: 999px;
  border: 1px solid var(--line);
  font-size: 0.74rem;
}

.topbar__state[data-running='true'] {
  color: var(--ok-400);
  border-color: color-mix(in srgb, var(--ok-400) 45%, transparent);
}

.topbar__transport {
  font-size: 0.74rem;
  color: var(--ink-muted);
}

.topbar__cursor {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.4rem;
  font-size: 0.74rem;
}

.topbar__cursor .topbar__label {
  text-transform: none;
  letter-spacing: 0;
  font-size: 0.74rem;
}

.topbar__cursor-clear {
  font-size: 0.72rem;
  padding: 0.12rem 0.45rem;
}

/* Unknown, not zero: the chip states the window boundary in the same token the
   inspector uses for an unknown value. */
.topbar__cursor-notice {
  color: var(--state-unknown);
}

/* Missing calendar metadata is unknown, not a fabricated 24-hour day. */
.topbar__unknown {
  color: var(--state-unknown);
  text-transform: none;
  letter-spacing: 0;
  font-size: 0.74rem;
}

.topbar__sep {
  color: var(--ink-muted);
}

.topbar__transport[data-stale='true'],
.topbar__stale {
  color: var(--amber-300);
}

.topbar__stale {
  font-size: 0.74rem;
}

.topbar__controls,
.cluster {
  display: flex;
  flex-wrap: wrap;
  align-items: end;
  gap: 0.4rem 0.5rem;
}

.topbar__field {
  display: inline-flex;
  flex-direction: column;
  gap: 0.15rem;
}

.stepper {
  display: inline-flex;
  align-items: stretch;
}

.stepper input {
  width: 4.2rem;
  text-align: center;
  border-radius: 0;
}

.stepper button {
  padding-inline: 0.45rem;
}

.topbar__speed {
  min-width: 9rem;
}

.topbar__speed input[type='range'] {
  width: 9rem;
  accent-color: var(--teal-400);
}

.topbar__speedvalue,
.topbar__resolved {
  font-size: 0.76rem;
  color: var(--ink-soft);
}

.topbar__resolved {
  align-self: center;
}

.topbar__play {
  min-width: 4.6rem;
  font-weight: 640;
}

.preset {
  font-size: 0.8rem;
}

button,
input {
  font: inherit;
}

.topbar :deep(button),
.topbar input {
  color: var(--ink);
  background: var(--navy-750);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  padding: 0.32rem 0.55rem;
}

.topbar button {
  cursor: pointer;
}

.topbar button:disabled,
.topbar input:disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

@media (max-width: 700px) {
  .topbar {
    position: static;
    gap: 0.5rem;
  }
  .topbar__speed input[type='range'] {
    width: 6.5rem;
  }
}
</style>
