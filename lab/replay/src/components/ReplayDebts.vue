<script setup lang="ts">
/**
 * "Debts and recovery" for one recorded frame.
 *
 * The same read-only panel the live view shows, fed by the frame's World, by
 * what the regime saved beside it and by the runtime events the file saved
 * for each frame up to this one. A frame without saved events or without
 * saved regime state is unknown there, not empty.
 */
import { computed } from 'vue'

import type { Frame } from '../model/replay'
import AllegiancePanel from './AllegiancePanel.vue'
import RecoveryPanel from './RecoveryPanel.vue'

const props = defineProps<{
  frame: Frame
  /** Every frame of the file, in order; the frame alone where not given. */
  frames?: readonly Frame[]
  quantityScale: number
}>()

/** The frames up to the one shown: what was recorded so far. */
const past = computed(() => {
  const all = props.frames ?? [props.frame]
  const at = all.indexOf(props.frame)
  return at < 0 ? [props.frame] : all.slice(0, at + 1)
})
const events = computed(() => past.value.flatMap((frame) => frame.events ?? []))
const own = computed(() => props.frame.events !== undefined)
const gaps = computed(() => own.value && past.value.some((frame) => frame.events === undefined))
/**
 * Without a saved regime state only the events tell who is at large, and only
 * where they were saved all the way to this frame: across a gap somebody may
 * have been brought back.
 */
const custodyUnknown = computed(() =>
  props.frame.regimeState === undefined && past.value.some((frame) => frame.events === undefined))
</script>

<template>
  <div class="replay-debts">
    <p class="panel-lead">
      Debts, custody and acts recorded in this World snapshot<template v-if="own">, with the runtime events the file
        saved up to this frame.</template><template v-else>. This file saved no runtime event window for this frame,
        so what only events tell (court acts, lost shipments) is not shown here.</template>
    </p>
    <p v-if="gaps" class="panel-lead">
      An earlier frame saved no events: what happened before it is not known here.
    </p>
    <p v-if="frame.regimeState === undefined" class="panel-lead">
      This file saved no regime state for this frame: who escaped from custody is not known here.
    </p>
    <RecoveryPanel
      :world="frame.world"
      :events="events"
      :quantity-scale="quantityScale"
      :regime-state="frame.regimeState"
      :custody-unknown="custodyUnknown"
    />
    <AllegiancePanel
      :world="frame.world"
      :events="events"
      :quantity-scale="quantityScale"
      :events-unknown="past.some((frame) => frame.events === undefined)"
      :regime-state="frame.regimeState"
    />
  </div>
</template>
