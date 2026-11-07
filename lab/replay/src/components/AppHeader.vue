<script setup lang="ts">
import type { ReplayDocument } from '../model/replay'

defineProps<{ document: ReplayDocument }>()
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

    <p class="scenario mono" :title="document.source.note">
      {{ document.source.scenario }}
    </p>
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
  gap: 0.75rem 1.5rem;
  align-items: flex-end;
  justify-content: space-between;
  padding-bottom: 0.75rem;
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
  color: var(--navy-900);
  background: var(--teal-400);
}

.badge--readonly {
  color: var(--amber-300);
  background: color-mix(in srgb, var(--amber-400) 10%, transparent);
  border-color: color-mix(in srgb, var(--amber-400) 45%, transparent);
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
  border: 1px solid color-mix(in srgb, var(--teal-400) 25%, transparent);
  border-left: 3px solid var(--teal-500);
  background: var(--navy-800);
  border-radius: var(--radius-sm);
  color: var(--ink-soft);
  font-size: 0.83rem;
}
</style>
