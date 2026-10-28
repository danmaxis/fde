<script setup lang="ts">
import type { ReplayDocument } from '../model/replay'
import type { FrameSelection } from '../model/projections'

const props = defineProps<{
  document: ReplayDocument
  selection: FrameSelection
}>()


const scenario = props.document.source.scenario
</script>

<template>
  <header class="app-header">
    <div class="identity">
      <p class="eyebrow">FDE Laboratory</p>
      <h1>
        {{ document.title }}
        <span class="subtitle">Scripted scenario replay</span>
      </h1>
      <div class="badges" role="list" aria-label="Viewer mode">
        <span class="badge badge--scripted" role="listitem">SCRIPTED REPLAY</span>
        <span class="badge badge--readonly" role="listitem">READ ONLY</span>
      </div>
    </div>

    <div class="positioner">
      <dl class="position">
        <div>
          <dt>Tick</dt>
          <dd class="mono">{{ selection.frame.tick }}</dd>
        </div>
        <div>
          <dt>Frame</dt>
          <dd class="mono">{{ selection.position }} <span class="dim">/ {{ selection.total }}</span></dd>
        </div>
        <div>
          <dt>Frame id</dt>
          <dd class="mono small">{{ selection.frame.id }}</dd>
        </div>
      </dl>
      <p class="scenario mono" :title="document.source.note">
        {{ scenario }}
      </p>
    </div>
  </header>

  <p class="replay-notice" role="note">
    <span aria-hidden="true">▣</span>
    This page replays frames recorded by the Rust exporter. There is no live engine, no
    free-running clock and no way to change state from the browser — the controls only
    move between recorded frames.
  </p>
</template>

<style scoped>
.app-header {
  display: flex;
  flex-wrap: wrap;
  gap: 1rem 1.5rem;
  align-items: flex-end;
  justify-content: space-between;
  padding-bottom: 0.9rem;
  border-bottom: 1px solid var(--line);
}

.identity {
  display: flex;
  flex-direction: column;
  gap: 0.45rem;
  min-width: 18rem;
}

.eyebrow {
  font-size: 0.72rem;
  letter-spacing: 0.22em;
  text-transform: uppercase;
  color: var(--teal-300);
  font-weight: 700;
}

h1 {
  font-size: clamp(1.15rem, 2.4vw, 1.6rem);
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.55rem;
}

.subtitle {
  font-size: 0.78rem;
  font-weight: 500;
  letter-spacing: 0.04em;
  color: var(--ink-muted);
  text-transform: uppercase;
}

.badges {
  display: flex;
  gap: 0.4rem;
  flex-wrap: wrap;
}

.badge {
  font-family: var(--mono);
  font-size: 0.68rem;
  letter-spacing: 0.14em;
  padding: 0.2rem 0.5rem;
  border-radius: 999px;
  border: 1px solid transparent;
  font-weight: 700;
}

.badge--scripted {
  color: #04211f;
  background: var(--teal-400);
}

.badge--readonly {
  color: var(--amber-300);
  background: rgba(247, 192, 92, 0.1);
  border-color: rgba(247, 192, 92, 0.45);
}

.positioner {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
  align-items: flex-start;
}

@media (min-width: 760px) {
  .positioner {
    align-items: flex-end;
    text-align: right;
  }
}

.position {
  display: flex;
  gap: 1.1rem;
  margin: 0;
  flex-wrap: wrap;
}

.position div {
  display: flex;
  flex-direction: column;
  gap: 0.1rem;
}

.position dt {
  font-size: 0.66rem;
  letter-spacing: 0.14em;
  text-transform: uppercase;
  color: var(--ink-muted);
}

.position dd {
  margin: 0;
  font-size: 1.15rem;
  font-weight: 600;
  color: var(--ink);
}

.position dd.small {
  font-size: 0.8rem;
  color: var(--ink-soft);
}

.dim {
  color: var(--ink-muted);
  font-weight: 400;
  font-size: 0.85rem;
}

.scenario {
  font-size: 0.72rem;
  color: var(--ink-muted);
  margin: 0;
}

.replay-notice {
  display: flex;
  gap: 0.55rem;
  align-items: flex-start;
  padding: 0.6rem 0.8rem;
  border: 1px solid rgba(79, 209, 197, 0.25);
  border-left: 3px solid var(--teal-500);
  background: rgba(20, 34, 53, 0.55);
  border-radius: var(--radius-sm);
  color: var(--ink-soft);
  font-size: 0.83rem;
}
</style>
