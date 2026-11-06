<script setup lang="ts">
/**
 * Playback controls for the replay shell, rendered inside the sticky top bar so
 * the slider and the play/step buttons stay reachable while scrolling. The
 * controls never leave the recorded frame order: "Replay" only advances through
 * frames the exporter wrote.
 */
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

/** Ticks can repeat, so the tick is shown with the step position. */
function stepLabel(tick: number, position: number): string {
  return `Tick ${tick}, step ${position}`
}
</script>

<template>
  <div class="timeline">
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
</template>

<style scoped>
.timeline {
  display: flex;
  align-items: center;
  gap: 0.45rem;
  flex-wrap: nowrap;
  min-width: 0;
}

.btn {
  display: inline-flex;
  align-items: center;
  gap: 0.35rem;
  padding: 0.38rem 0.7rem;
  font: inherit;
  font-size: 0.8rem;
  font-weight: 600;
  color: var(--ink);
  background: var(--navy-750);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  cursor: pointer;
}

.btn:hover:not(:disabled) {
  border-color: var(--teal-500);
  color: var(--ink);
}

.btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.btn--accent {
  color: var(--navy-900);
  background: var(--teal-400);
  border-color: var(--teal-400);
}

.btn--accent:hover:not(:disabled) {
  background: var(--teal-300);
  color: var(--navy-900);
}

.range {
  flex: 1 1 8rem;
  display: flex;
  min-width: 4rem;
}

input[type='range'] {
  width: 100%;
  accent-color: var(--teal-400);
  cursor: pointer;
}

@media (max-width: 700px) {
  .timeline {
    flex-wrap: wrap;
    width: 100%;
  }
}
</style>
