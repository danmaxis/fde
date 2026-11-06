<script setup lang="ts">
/**
 * Tab strip for the replay shell. It mirrors the live strip's layout and
 * keyboard contract, but only offers tabs the recorded export can fill. The
 * active tab lives in the URL hash, so a reload or a shared link reopens the
 * same view; the component only reports the chosen tab.
 *
 * `LiveTabs.vue` is hard-wired to the seven live tabs, so this is a separate
 * component rather than an edit: the live shell's contract stays untouched.
 */
import {
  REPLAY_SHORTCUTS,
  REPLAY_TABS,
  REPLAY_TAB_DIGITS,
  REPLAY_TAB_LABELS,
  type ReplayTab,
} from '../model/replayShell'

defineProps<{ tab: ReplayTab }>()
const emit = defineEmits<{ select: [tab: ReplayTab] }>()

function digit(tab: ReplayTab): string {
  return Object.entries(REPLAY_TAB_DIGITS).find(([, value]) => value === tab)?.[0] ?? ''
}
</script>

<template>
  <nav class="tabs" aria-label="Replay views">
    <div class="tabs__list" role="tablist" aria-orientation="horizontal">
      <button v-for="entry in REPLAY_TABS" :key="entry" type="button" role="tab"
        :id="`tab-${entry}`" :aria-selected="entry === tab" :aria-controls="`panel-${entry}`"
        :aria-current="entry === tab ? 'page' : undefined"
        :tabindex="entry === tab ? 0 : -1"
        class="tabs__tab" :data-active="entry === tab"
        @click="emit('select', entry)">
        {{ REPLAY_TAB_LABELS[entry] }}
        <span class="tabs__key" aria-hidden="true">{{ digit(entry) }}</span>
      </button>
    </div>
    <p class="tabs__hint">
      {{ REPLAY_SHORTCUTS }}
      The active tab and frame live in the URL hash, so a reload or a shared link reopens the
      same recorded view.
    </p>
  </nav>
</template>

<style scoped>
.tabs {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.4rem;
  min-width: 0;
  background: var(--navy-900);
  padding-block: 0.35rem;
  border-bottom: 1px solid var(--line-soft);
}

.tabs__list {
  display: flex;
  gap: 0.25rem;
  overflow-x: auto;
  min-width: 0;
  scrollbar-width: thin;
}

.tabs__tab {
  flex: 0 0 auto;
  display: inline-flex;
  align-items: baseline;
  gap: 0.35rem;
  padding: 0.35rem 0.7rem;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--ink-soft);
  font: inherit;
  cursor: pointer;
  white-space: nowrap;
}

.tabs__tab:hover {
  color: var(--ink);
  border-color: var(--line);
}

.tabs__tab[data-active='true'] {
  color: var(--navy-900);
  background: var(--teal-300);
  border-color: var(--teal-300);
  font-weight: 640;
}

.tabs__key {
  font-family: var(--mono);
  font-size: 0.68rem;
  opacity: 0.65;
  border: 1px solid currentColor;
  border-radius: 4px;
  padding: 0 0.2rem;
}

.tabs__hint {
  font-size: 0.72rem;
  color: var(--ink-muted);
}
</style>
