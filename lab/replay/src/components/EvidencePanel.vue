<script setup lang="ts">
import { computed, ref } from 'vue'

import { labelCase, quantityText } from '../format'
import type { Frame, ReplayDocument } from '../model/replay'
import type { EvidenceView } from '../model/projections'

const props = defineProps<{
  document: ReplayDocument
  frame: Frame
  evidence: EvidenceView
}>()

const scale = computed(() => props.document.quantityScale)
const openRowId = ref<number | null>(null)
const openReceiptKey = ref<string | null>(null)

const frameJson = computed(() => JSON.stringify(props.frame, null, 2))

const hasText = computed(
  () => props.frame.title.trim().length > 0 || props.frame.description.trim().length > 0,
)

function toggleRow(id: number): void {
  openRowId.value = openRowId.value === id ? null : id
}

function toggleReceipt(key: string): void {
  openReceiptKey.value = openReceiptKey.value === key ? null : key
}

/** Download the current frame as JSON. Purely local: a Blob, no server write. */
function downloadFrame(): void {
  const payload = JSON.stringify(props.frame, null, 2)
  const blob = new Blob([payload], { type: 'application/json' })
  const url = URL.createObjectURL(blob)
  const anchor = document.createElement('a')
  anchor.href = url
  anchor.download = `${props.frame.id}.json`
  anchor.rel = 'noopener'
  document.body.append(anchor)
  anchor.click()
  anchor.remove()
  URL.revokeObjectURL(url)
}
</script>

<template>
  <div class="evidence-area">
    <section class="panel" aria-labelledby="event-heading">
      <div class="panel__head">
        <h2 id="event-heading">Recorded event</h2>
        <p class="hint">Title and description come from the export. No cause is inferred here.</p>
      </div>

      <div v-if="hasText" class="event">
        <h3 v-if="frame.title.trim().length > 0">{{ frame.title }}</h3>
        <p v-if="frame.description.trim().length > 0" class="event__desc">{{ frame.description }}</p>
        <p class="event__meta mono">
          frame {{ frame.id }} · tick {{ frame.tick }}
        </p>
      </div>
      <p v-else class="empty" role="status">
        This frame has no recorded title or description. Nothing has been invented to fill the gap.
      </p>

      <p class="caveat">
        The causality chain shown in FDE-09 is not part of this export contract, so this page does not
        draw one. Evidence below is the actual ledger and journal rows the frame names.
      </p>

      <button type="button" class="btn" @click="downloadFrame">
        Download this frame's JSON ({{ frame.id }}.json)
      </button>
    </section>

    <section class="panel" aria-labelledby="evidence-heading">
      <div class="panel__head">
        <h2 id="evidence-heading">Evidence ledger</h2>
        <p class="hint">
          Rows new in this frame only — {{ evidence.ledgerRows.length }} resolved of
          {{ frame.evidence.ledgerIds.length }} named.
        </p>
      </div>

      <p v-if="frame.evidence.ledgerIds.length === 0" class="empty" role="status">
        No ledger rows are recorded as new in this frame.
      </p>
      <ul v-else-if="evidence.ledgerRows.length > 0" class="ledger">
        <li v-for="row in evidence.ledgerRows" :key="row.id">
          <button
            type="button"
            class="ledger__row"
            :aria-expanded="openRowId === row.id"
            :aria-controls="`ledger-json-${row.id}`"
            @click="toggleRow(row.id)"
          >
            <span class="ledger__id mono">#{{ row.id }}</span>
            <span class="ledger__cause">{{ labelCase(row.cause) }}</span>
            <span class="ledger__flow mono">
              {{ row.fromLabel }} → {{ row.toLabel }}
            </span>
            <span class="ledger__amount mono">
              {{ quantityText(row.quantity, scale) }} {{ row.resourceLabel }}
            </span>
          </button>
          <div v-if="openRowId === row.id" :id="`ledger-json-${row.id}`" class="json-block">
            <p class="json-block__meta mono">
              tick {{ row.tick ?? '—' }} · {{ row.operation }} · {{ row.movement }}
            </p>
            <pre class="json mono">{{ JSON.stringify(row.raw, null, 2) }}</pre>
          </div>
        </li>
      </ul>

      <p v-if="evidence.missingLedgerIds.length > 0" class="unknown-note" role="alert">
        Named ledger ids not present in this snapshot:
        <span class="mono">{{ evidence.missingLedgerIds.join(', ') }}</span>. They are not shown as
        verified evidence.
      </p>
    </section>

    <section class="panel" aria-labelledby="receipts-heading">
      <div class="panel__head">
        <h2 id="receipts-heading">Journal receipts</h2>
        <p class="hint">Each reference is resolved in its own journal; unmatched ids are reported.</p>
      </div>

      <ul v-if="evidence.receipts.length > 0" class="receipts">
        <li v-for="receipt in evidence.receipts" :key="`${receipt.store}-${receipt.id}`">
          <button
            type="button"
            class="receipt"
            :class="{ 'receipt--missing': !receipt.found }"
            :aria-expanded="openReceiptKey === `${receipt.store}-${receipt.id}`"
            :aria-controls="`receipt-json-${receipt.store}-${receipt.id}`"
            @click="toggleReceipt(`${receipt.store}-${receipt.id}`)"
          >
            <span class="receipt__store">{{ receipt.store }}</span>
            <span class="receipt__id mono">{{ receipt.id }}</span>
            <span class="receipt__state">{{ receipt.found ? 'resolved' : 'missing' }}</span>
            <span class="receipt__summary">{{ receipt.summary }}</span>
          </button>
          <div
            v-if="openReceiptKey === `${receipt.store}-${receipt.id}`"
            :id="`receipt-json-${receipt.store}-${receipt.id}`"
            class="json-block"
          >
            <pre class="json mono">{{ JSON.stringify(receipt.raw, null, 2) }}</pre>
          </div>
        </li>
      </ul>
      <p v-else class="empty" role="status">No receipts are referenced by this frame.</p>
    </section>

    <section class="panel panel--full" aria-labelledby="snapshot-json-heading">
      <details class="snapshot">
        <summary id="snapshot-json-heading">Full frame JSON (schema_version 1 frame record)</summary>
        <p class="hint">
          The embedded <code>world</code> is the complete serialized Rust World at this step, exactly as
          exported. Large snapshots can be slow to expand.
        </p>
        <pre class="json json--tall mono">{{ frameJson }}</pre>
      </details>
    </section>
  </div>
</template>

<style scoped>
.evidence-area {
  display: grid;
  gap: 0.75rem;
  grid-template-columns: repeat(auto-fit, minmax(min(20rem, 100%), 1fr));
}

.panel {
  display: flex;
  flex-direction: column;
  gap: 0.55rem;
  padding: 0.8rem 0.9rem;
  background: var(--navy-800);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  min-width: 0;
}

.panel--full {
  grid-column: 1 / -1;
}

.panel__head {
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
}

h2 {
  font-size: 0.76rem;
  letter-spacing: 0.15em;
  text-transform: uppercase;
  color: var(--teal-300);
}

.hint {
  font-size: 0.73rem;
  color: var(--ink-muted);
}

.empty {
  font-size: 0.78rem;
  color: var(--ink-muted);
  border: 1px dashed var(--line);
  border-radius: var(--radius-sm);
  padding: 0.45rem 0.6rem;
}

.event {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
}

h3 {
  font-size: 0.95rem;
}

.event__desc {
  font-size: 0.84rem;
  color: var(--ink-soft);
}

.event__meta {
  font-size: 0.7rem;
  color: var(--ink-muted);
}

.caveat {
  font-size: 0.76rem;
  color: var(--amber-300);
  border-left: 2px solid var(--amber-600);
  padding-left: 0.5rem;
}

.btn {
  align-self: flex-start;
  padding: 0.4rem 0.7rem;
  font: inherit;
  font-size: 0.78rem;
  font-weight: 600;
  color: var(--ink);
  background: var(--navy-750);
  border: 1px solid var(--line);
  border-radius: var(--radius-sm);
  cursor: pointer;
}

.btn:hover {
  border-color: var(--teal-500);
}

.ledger,
.receipts {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 0.3rem;
}

.ledger__row,
.receipt {
  width: 100%;
  text-align: left;
  font: inherit;
  display: grid;
  gap: 0.1rem 0.5rem;
  padding: 0.4rem 0.55rem;
  background: var(--navy-750);
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
  color: var(--ink-soft);
  cursor: pointer;
}

.ledger__row {
  grid-template-columns: auto 1fr auto;
  grid-template-areas:
    'id cause amount'
    'flow flow flow';
}

.ledger__row:hover,
.receipt:hover {
  border-color: var(--teal-700);
}

.ledger__id {
  grid-area: id;
  font-size: 0.7rem;
  color: var(--ink-muted);
}

.ledger__cause {
  grid-area: cause;
  font-size: 0.8rem;
  color: var(--ink);
}

.ledger__amount {
  grid-area: amount;
  font-size: 0.74rem;
  color: var(--teal-300);
  text-align: right;
}

.ledger__flow {
  grid-area: flow;
  font-size: 0.72rem;
  color: var(--ink-muted);
}

.receipt {
  grid-template-columns: auto 1fr auto;
  grid-template-areas:
    'store id state'
    'summary summary summary';
}

.receipt--missing {
  border-color: color-mix(in srgb, var(--danger-500) 40%, transparent);
}

.receipt__store {
  grid-area: store;
  font-size: 0.64rem;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--teal-300);
}

.receipt--missing .receipt__store {
  color: var(--danger-300);
}

.receipt__id {
  grid-area: id;
  font-size: 0.74rem;
  color: var(--ink);
  overflow-wrap: anywhere;
}

.receipt__state {
  grid-area: state;
  font-size: 0.64rem;
  text-transform: uppercase;
  letter-spacing: 0.07em;
  color: var(--ink-muted);
}

.receipt__summary {
  grid-area: summary;
  font-size: 0.73rem;
  color: var(--ink-muted);
}

.json-block {
  margin-top: 0.25rem;
  border: 1px solid var(--line-soft);
  border-radius: var(--radius-sm);
  background: var(--navy-900);
  padding: 0.4rem 0.5rem;
}

.json-block__meta {
  font-size: 0.68rem;
  color: var(--ink-muted);
  margin-bottom: 0.25rem;
}

.json {
  margin: 0;
  font-size: 0.7rem;
  line-height: 1.45;
  color: var(--ink-soft);
  overflow-x: auto;
  white-space: pre;
}

.json--tall {
  max-height: 28rem;
  overflow: auto;
}

.unknown-note {
  font-size: 0.76rem;
  color: var(--amber-300);
}

.snapshot {
  display: flex;
  flex-direction: column;
  gap: 0.4rem;
}

summary {
  cursor: pointer;
  font-size: 0.78rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--teal-300);
  font-weight: 600;
}

code {
  font-family: var(--mono);
  font-size: 0.85em;
  color: var(--amber-300);
}
</style>
