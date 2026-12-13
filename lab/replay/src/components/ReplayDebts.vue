<script setup lang="ts">
/**
 * "Debts and recovery" for one recorded frame.
 *
 * The same read-only panel the live view shows, fed by the frame's World and
 * by what the regime saved beside it. A recorded file carries no event
 * window, so what is only told by events (court acts, lost shipments) is not
 * shown; a frame without saved regime state is unknown there, not empty.
 */
import type { Frame } from '../model/replay'
import RecoveryPanel from './RecoveryPanel.vue'

defineProps<{
  frame: Frame
  quantityScale: number
}>()
</script>

<template>
  <div class="replay-debts">
    <p class="panel-lead">
      Debts, custody and acts recorded in this World snapshot. The scripted export carries
      no runtime event window, so what only events tell (court acts, lost shipments) is not shown here.
    </p>
    <p v-if="frame.regimeState === undefined" class="panel-lead">
      This file saved no regime state for this frame: who escaped from custody is not known here.
    </p>
    <RecoveryPanel
      :world="frame.world"
      :quantity-scale="quantityScale"
      :regime-state="frame.regimeState"
    />
  </div>
</template>
