<script setup lang="ts">
/**
 * Tab strip for the live shell. The active tab lives in the URL hash, so a
 * reload or a shared link reopens the same view; the component only reports the
 * chosen tab.
 */
import { LIVE_TABS, LIVE_TAB_LABELS, TAB_DIGITS, type LiveTab } from '../model/liveView'
import type { ShortcutHint } from '../model/liveChrome'

withDefaults(defineProps<{ tab: LiveTab; keys?: ShortcutHint }>(), { keys: 'below' })
const emit = defineEmits<{ select: [tab: LiveTab] }>()

function digit(tab: LiveTab): string {
  return Object.entries(TAB_DIGITS).find(([, value]) => value === tab)?.[0] ?? ''
}
</script>

<template>
  <nav class="tabs" aria-label="Live views">
    <div class="tabs__list" role="tablist" aria-orientation="horizontal">
      <button v-for="entry in LIVE_TABS" :key="entry" type="button" role="tab"
        :id="`tab-${entry}`" :aria-selected="entry === tab" :aria-controls="`panel-${entry}`"
        :aria-current="entry === tab ? 'page' : undefined"
        :tabindex="entry === tab ? 0 : -1"
        class="tabs__tab" :data-active="entry === tab"
        @click="emit('select', entry)">
        {{ LIVE_TAB_LABELS[entry] }}
        <span class="tabs__key" aria-hidden="true">{{ digit(entry) }}</span>
      </button>
    </div>
    <p v-if="keys === 'below'" class="tabs__hint">
      Press 1–7 to switch tabs, space to play or pause, period to advance one tick,
      brackets to move the tick cursor. Shortcuts are ignored while typing in a field.
    </p>
  </nav>
</template>

<style scoped>
.tabs {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.4rem;
  min-width: 0;
  position: sticky;
  top: var(--topbar-height, 0);
  z-index: 30;
  background: color-mix(in srgb, var(--navy-900) 94%, transparent);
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

@media (max-width: 700px) {
  .tabs {
    position: static;
  }
}
</style>
