<script setup lang="ts">
import { computed } from 'vue'

import { quantityText } from '../format'
import type { ReplayDocument } from '../model/replay'
import type { AccountView } from '../model/projections'

const props = defineProps<{
  document: ReplayDocument
  accounts: readonly AccountView[]
  selectedAccountId: number | null
}>()

const emit = defineEmits<{ (event: 'select-account', id: number): void }>()

const scale = computed(() => props.document.quantityScale)

const affiliationLabel: Record<AccountView['affiliation'], string> = {
  independent: 'Independent',
  affiliated: 'Affiliated',
  unknown: 'Affiliation unknown',
}
</script>

<template>
  <section class="accounts" aria-labelledby="accounts-heading">
    <div class="accounts__head">
      <h2 id="accounts-heading">Accounts and stock buckets</h2>
      <p class="hint">
        Every recorded account; amounts in {{ document.labels.resources['3'] ?? 'credits' }}-style units
        at scale 1/{{ scale }}. Reserved and in-transit stock is never shown as available.
      </p>
    </div>

    <p v-if="accounts.length === 0" class="empty" role="status">
      No readable accounts in this frame's snapshot. The export may be truncated, or the account
      map could not be parsed — this is not the same as an empty world.
    </p>

    <ul v-else class="cards">
      <li v-for="account in accounts" :key="account.id">
        <button
          type="button"
          class="card"
          :class="{ 'card--selected': account.id === selectedAccountId }"
          :aria-pressed="account.id === selectedAccountId"
          @click="emit('select-account', account.id)"
        >
          <span class="card__top">
            <span class="card__name">{{ account.label }}</span>
            <span class="card__id mono">#{{ account.id }}</span>
          </span>
          <span class="card__owner">
            {{ account.ownerLabel }}
            <span class="tag" :data-affiliation="account.affiliation">
              {{ affiliationLabel[account.affiliation] }}
            </span>
          </span>

          <span v-if="account.resources.length === 0" class="card__empty">
            No resource balances recorded for this account.
          </span>
          <span v-else class="resource-list">
            <span v-for="resource in account.resources" :key="resource.resourceId" class="resource">
              <span class="resource__name">{{ resource.resourceLabel }}</span>
              <span class="resource__buckets mono">
                <span>avail {{ quantityText(resource.balance.available, scale) }}</span>
                <span>resv {{ quantityText(resource.balance.reserved, scale) }}</span>
                <span>transit {{ quantityText(resource.balance.inTransit, scale) }}</span>
                <span>inacc {{ quantityText(resource.balance.inaccessible, scale) }}</span>
                <span class="resource__total">total {{ quantityText(resource.balance.total, scale) }}</span>
              </span>
            </span>
          </span>
        </button>
      </li>
    </ul>
  </section>
</template>

<style scoped>
.accounts {
  display: flex;
  flex-direction: column;
  gap: 0.6rem;
}

.accounts__head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.25rem 0.8rem;
}

h2 {
  font-size: 0.78rem;
  letter-spacing: 0.16em;
  text-transform: uppercase;
  color: var(--teal-300);
}

.hint {
  font-size: 0.76rem;
  color: var(--ink-muted);
  max-width: 62ch;
}

.empty {
  font-size: 0.82rem;
  color: var(--amber-300);
  border: 1px dashed color-mix(in srgb, var(--amber-400) 35%, transparent);
  border-radius: var(--radius-sm);
  padding: 0.6rem 0.8rem;
}

.cards {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  gap: 0.65rem;
  grid-template-columns: repeat(auto-fill, minmax(min(17rem, 100%), 1fr));
}

.card {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
  width: 100%;
  height: 100%;
  text-align: left;
  font: inherit;
  padding: 0.7rem 0.8rem;
  background: var(--navy-800);
  border: 1px solid var(--line);
  border-radius: var(--radius);
  color: var(--ink-soft);
  cursor: pointer;
}

.card:hover {
  border-color: var(--teal-700);
}

.card--selected {
  border-color: var(--teal-400);
  background: color-mix(in srgb, var(--teal-500) 10%, var(--navy-800));
}

.card__top {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5rem;
}

.card__name {
  font-weight: 620;
  color: var(--ink);
  font-size: 0.92rem;
}

.card__id {
  font-size: 0.7rem;
  color: var(--ink-muted);
}

.card__owner {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.4rem;
  font-size: 0.78rem;
  color: var(--ink-muted);
}

.tag {
  font-size: 0.66rem;
  letter-spacing: 0.06em;
  text-transform: uppercase;
  padding: 0.05rem 0.35rem;
  border-radius: 999px;
  border: 1px solid var(--line);
}

.tag[data-affiliation='independent'] {
  color: var(--amber-300);
  border-color: color-mix(in srgb, var(--amber-400) 40%, transparent);
}

.tag[data-affiliation='affiliated'] {
  color: var(--teal-300);
  border-color: color-mix(in srgb, var(--teal-400) 40%, transparent);
}

.card__empty {
  font-size: 0.76rem;
  color: var(--ink-muted);
}

.resource-list {
  display: flex;
  flex-direction: column;
  gap: 0.35rem;
  border-top: 1px solid var(--line-soft);
  padding-top: 0.35rem;
}

.resource {
  display: flex;
  flex-direction: column;
  gap: 0.1rem;
}

.resource__name {
  font-size: 0.74rem;
  color: var(--teal-300);
  letter-spacing: 0.05em;
}

.resource__buckets {
  display: flex;
  flex-wrap: wrap;
  gap: 0.15rem 0.7rem;
  font-size: 0.72rem;
  color: var(--ink-muted);
}

.resource__total {
  color: var(--ink-soft);
}
</style>
