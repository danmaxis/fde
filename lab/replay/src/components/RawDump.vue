<script setup lang="ts">
/**
 * One collapsed raw dump on the Debug tab.
 *
 * The summary names the dump, states how much it holds (renderable records and
 * the UTF-8 byte length of the exact JSON that is rendered and copied) and
 * offers a Copy button, without opening the disclosure. The slot keeps the full
 * content in the document, so collapsing hides nothing that expansion cannot
 * reach. Copy reports its own state; a browser without the Clipboard API says so
 * instead of pretending the copy succeeded.
 */
import { computed, ref } from 'vue'

import { dumpSizeText } from '../model/rawDump'

const props = withDefaults(defineProps<{
  /** What the dump is, in the operator's words. */
  name: string
  /** Records the dump renders; `unit` names them (record, sample, …). Null when
   * the dump is not a collection, so the summary states bytes only. */
  records: number | null
  /** UTF-8 bytes of `text`, the JSON that is rendered and copied. */
  bytes: number
  /** The exact text the Copy button writes to the clipboard. */
  text: string
  unit?: string
  /** Render expanded from the first paint; collapsed is the default. */
  open?: boolean
}>(), { unit: 'record', open: false, records: null })

const state = ref<'idle' | 'copied' | 'failed' | 'unavailable'>('idle')
const sizeText = computed(() => props.records === null
  ? `${props.bytes} bytes`
  : dumpSizeText(props.records, props.bytes, props.unit))
const stateText = computed(() => {
  if (state.value === 'copied') return 'Copied'
  if (state.value === 'failed') return 'Copy failed'
  if (state.value === 'unavailable') return 'Copy unavailable in this browser'
  return ''
})

async function copy(): Promise<void> {
  if (typeof navigator === 'undefined' || navigator.clipboard === undefined) {
    state.value = 'unavailable'
    return
  }
  try {
    await navigator.clipboard.writeText(props.text)
    state.value = 'copied'
  } catch {
    state.value = 'failed'
  }
}
</script>

<template>
  <details class="dump" :open="open">
    <summary class="dump__summary">
      <span class="dump__name">{{ name }}</span>
      <span class="dump__size mono">{{ sizeText }}</span>
      <button type="button" class="dump__copy" @click.stop.prevent="copy">Copy</button>
      <span class="dump__state" role="status">{{ stateText }}</span>
    </summary>
    <div class="dump__body">
      <slot />
    </div>
  </details>
</template>

<style scoped>
.dump {
  border: 1px solid var(--line);
  border-radius: var(--radius);
  background: var(--surface-panel);
  padding: 0.45rem 0.65rem;
  min-width: 0;
}
.dump__summary {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.35rem 0.7rem;
  cursor: pointer;
  list-style-position: inside;
}
.dump__name { font-weight: 620; color: var(--ink); }
.dump__size { font-size: 0.74rem; color: var(--ink-muted); }
.dump__copy {
  font: inherit;
  font-size: 0.72rem;
  padding: 0.05rem 0.4rem;
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  background: var(--surface-raised);
  color: var(--ink-soft);
  cursor: pointer;
}
.dump__state { font-size: 0.7rem; color: var(--teal-300); }
.dump__body { margin-top: 0.55rem; min-width: 0; }
</style>
