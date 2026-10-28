<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'

import type { ReplayDocument } from '../model/replay'
import type { FrameSelection } from '../model/projections'

const props = defineProps<{
  document: ReplayDocument
  selection: FrameSelection
}>()

const emit = defineEmits<{
  (event: 'select', index: number): void
  (event: 'step', delta: number): void
}>()

const playing = ref(false)
let timer: ReturnType<typeof setInterval> | null = null

const PLAY_INTERVAL_MS = 1200

function stop(): void {
  playing.value = false
  if (timer !== null) {
    clearInterval(timer)
    timer = null
  }
}

function toggleReplay(): void {
  if (playing.value) {
    stop()
    return
  }
  if (props.selection.isLast) {
    // Restarting from the beginning is an explicit navigation action, not a
    // simulated play: the frames are already recorded.
    emit('select', 0)
  }
  playing.value = true
  timer = setInterval(() => {
    if (props.selection.isLast) {
      stop()
      return
    }
    emit('step', 1)
  }, PLAY_INTERVAL_MS)
}

watch(
  () => props.document,
  () => stop(),
)

watch(
  () => props.selection.isLast,
  (isLast) => {
    if (isLast) stop()
  },
)

onBeforeUnmount(stop)

const rangeValue = computed({
  get: () => props.selection.position - 1,
  set: (value: number) => emit('select', value),
})

const steps = computed(() =>
  props.document.frames.map((frame, index) => ({
    index,
    id: frame.id,
    tick: frame.tick,
    title: frame.title.length > 0 ? frame.title : frame.description,
    position: index + 1,
  })),
)

/** Ticks can repeat, so the tick is shown with the step position. */
function stepLabel(tick: number, position: number): string {
  return `Tick ${tick}, step ${position}`
}
</script>

<template>
  <section class="timeline" aria-labelledby="timeline-heading">
    <div class="timeline__head">
      <h2 id="timeline-heading">Timeline</h2>
      <p class="hint">Recorded step order — ticks may repeat; each frame keeps its own id.</p>
    </div>

    <div class="controls">
      <button
        type="button"
        class="btn"
        :disabled="selection.isFirst"
        @click="emit('step', -1)"
      >
        <span aria-hidden="true">‹</span> Previous
      </button>

      <label class="range">
        <span class="visually-hidden">Frame position</span>
        <input
          v-model.number="rangeValue"
          type="range"
          min="0"
          :max="document.frames.length - 1"
          step="1"
          :aria-valuetext="stepLabel(selection.frame.tick, selection.position)"
        />
      </label>

      <button
        type="button"
        class="btn"
        :disabled="selection.isLast"
        @click="emit('step', 1)"
      >
        Next <span aria-hidden="true">›</span>
      </button>

      <button
        type="button"
        class="btn btn--accent"
        :aria-pressed="playing"
        @click="toggleReplay"
      >
        <span aria-hidden="true">{{ playing ? '❚❚' : '▶' }}</span>
        {{ playing ? 'Pause replay' : 'Replay' }}
      </button>
    </div>

    <p class="play-note" role="note">
      “Replay” only advances through the recorded frames. Nothing is simulated and no tick is
      ever computed in the browser.
    </p>

    <ol class="steps" aria-label="Recorded frames">
      <li v-for="step in steps" :key="step.id">
        <button
          type="button"
          class="step"
          :class="{ 'step--current': step.index === selection.position - 1 }"
          :aria-current="step.index === selection.position - 1 ? 'step' : undefined"
          @click="emit('select', step.index)"
        >
          <span class="step__pos mono">{{ step.position }}</span>
          <span class="step__tick mono">{{ stepLabel(step.tick, step.position) }}</span>
          <span class="step__title">{{ step.title }}</span>
        </button>
      </li>
    </ol>
  </section>
</template>

<style scoped>
.timeline {
  display: flex;
  flex-direction: column;
  gap: 0.7rem;
  padding: 0.9rem 1rem;
  background: linear-gradient(180deg, rgba(26, 44, 67, 0.65), rgba(16, 28, 45, 0.85));
  border: 1px solid var(--line);
  border-radius: var(--radius);
}

.timeline__head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.25rem 0.75rem;
}

h2 {
  font-size: 0.78rem;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: var(--teal-300);
}

.hint,
.play-note {
  font-size: 0.76rem;
  color: var(--ink-muted);
}

.controls {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  flex-wrap: wrap;
}

.btn {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.42rem 0.75rem;
  font: inherit;
  font-size: 0.82rem;
  font-weight: 600;
  color: var(--ink);
  background: var(--navy-750);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  cursor: pointer;
}

.btn:hover:not(:disabled) {
  border-color: var(--teal-500);
  color: #fff;
}

.btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.btn--accent {
  color: #04211f;
  background: var(--teal-400);
  border-color: var(--teal-400);
}

.btn--accent:hover:not(:disabled) {
  background: var(--teal-300);
  color: #04211f;
}

.range {
  flex: 1 1 12rem;
  display: flex;
  min-width: 6rem;
}

input[type='range'] {
  width: 100%;
  accent-color: var(--teal-400);
  cursor: pointer;
}

.steps {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 0.35rem;
  grid-template-columns: repeat(auto-fill, minmax(min(13.5rem, 100%), 1fr));
  max-height: 12.5rem;
  overflow-y: auto;
}

.step {
  width: 100%;
  display: grid;
  grid-template-columns: auto 1fr;
  grid-template-areas:
    'pos tick'
    'title title';
  gap: 0.1rem 0.45rem;
  text-align: left;
  font: inherit;
  padding: 0.4rem 0.55rem;
  background: rgba(8, 15, 26, 0.55);
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
  color: var(--ink-soft);
  cursor: pointer;
}

.step:hover {
  border-color: var(--teal-700);
  color: var(--ink);
}

.step--current {
  border-color: var(--teal-400);
  background: rgba(47, 179, 168, 0.14);
  color: var(--ink);
}

.step__pos {
  grid-area: pos;
  font-size: 0.68rem;
  color: var(--ink-muted);
}

.step--current .step__pos {
  color: var(--teal-300);
}

.step__tick {
  grid-area: tick;
  font-size: 0.7rem;
  color: var(--ink-muted);
}

.step__title {
  grid-area: title;
  font-size: 0.8rem;
  line-height: 1.3;
  overflow: hidden;
  text-overflow: ellipsis;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}
</style>
