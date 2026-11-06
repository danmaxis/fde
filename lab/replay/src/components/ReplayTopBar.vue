<script setup lang="ts">
/**
 * Sticky replay top bar: the scenario, the recorded tick and frame, and the
 * playback controls. It mirrors the live shell's top bar and keeps the frame
 * number and tick visible while a long panel scrolls. Presentation only: every
 * control emits an intent the parent applies to the frame index.
 */
import type { ReplayDocument } from '../model/replay'
import type { FrameSelection } from '../model/projections'
import ReplayTimeline from './ReplayTimeline.vue'

defineProps<{
  document: ReplayDocument
  selection: FrameSelection
}>()

const emit = defineEmits<{
  (event: 'select', index: number): void
  (event: 'step', delta: number): void
}>()
</script>

<template>
  <header class="topbar" role="banner" aria-label="Replay status">
    <div class="topbar__identity">
      <p class="topbar__scenario">{{ document.title }}</p>
      <p class="topbar__position">
        <span class="badge" role="note">SCRIPTED REPLAY</span>
        <span class="topbar__label">Tick</span>
        <strong class="mono" data-role="tick">{{ selection.frame.tick }}</strong>
        <span class="topbar__label">Frame</span>
        <strong class="mono" data-role="frame">{{ selection.position }}</strong>
        <span class="topbar__of mono">/ {{ selection.total }}</span>
        <span class="topbar__id mono">{{ selection.frame.id }}</span>
      </p>
      <p class="topbar__transport">
        Read-only playback of recorded frames — no engine runs in the browser.
      </p>
    </div>

    <ReplayTimeline
      :document="document"
      :selection="selection"
      @select="emit('select', $event)"
      @step="emit('step', $event)"
    />
  </header>
</template>

<style scoped>
.topbar {
  position: sticky;
  top: 0;
  z-index: 40;
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1.2rem;
  align-items: center;
  justify-content: space-between;
  padding: 0.55rem clamp(0.6rem, 1.6vw, 1rem);
  background: var(--navy-850);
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
  overflow-wrap: anywhere;
}

.topbar__position {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.3rem 0.45rem;
  font-size: 0.86rem;
}

.topbar__label {
  font-size: 0.66rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.topbar__of,
.topbar__id {
  color: var(--ink-muted);
  font-size: 0.74rem;
}

.badge {
  font-family: var(--mono);
  font-size: 0.66rem;
  letter-spacing: 0.12em;
  padding: 0.1rem 0.45rem;
  border-radius: 999px;
  border: 1px solid var(--teal-500);
  color: var(--teal-300);
  font-weight: 700;
}

.topbar__transport {
  font-size: 0.73rem;
  color: var(--ink-muted);
}

@media (max-width: 700px) {
  .topbar {
    position: static;
    gap: 0.4rem;
  }
}
</style>
