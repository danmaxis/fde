<script setup lang="ts">
defineProps<{
  errors?: readonly string[]
}>()

const emit = defineEmits<{ (event: 'retry'): void }>()
</script>

<template>
  <section class="state" role="alert" aria-labelledby="load-error-heading">
    <h1 id="load-error-heading">Replay data could not be loaded</h1>
    <p>
      The viewer fetched <code>/replay.json</code> but the payload is missing, unreachable or does
      not match the fixed export contract. Nothing is simulated or substituted to fill the gap.
    </p>

    <ul v-if="errors && errors.length > 0" class="errors">
      <li v-for="(error, index) in errors" :key="index">{{ error }}</li>
    </ul>

    <div class="actions">
      <button type="button" class="btn" @click="emit('retry')">Retry loading /replay.json</button>
    </div>

    <details class="help">
      <summary>How to produce this file</summary>
      <p>
        The Rust export worker writes a <code>replay.json</code> following the fixed contract
        (<code>schema_version: 1</code>) and the coordinator serves it next to the built viewer.
        Build the static bundle with <code>npm run build</code> and serve <code>dist/</code>; this
        page performs one <code>GET</code> and never mutates anything.
      </p>
    </details>
  </section>
</template>

<style scoped>
.state {
  margin: 3rem auto;
  max-width: 44rem;
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 1.25rem 1.35rem;
  background: var(--navy-800);
  border: 1px solid color-mix(in srgb, var(--danger-500) 35%, transparent);
  border-left: 3px solid var(--danger-500);
  border-radius: var(--radius);
}

h1 {
  font-size: 1.05rem;
  color: var(--ink);
}

p {
  font-size: 0.86rem;
  color: var(--ink-soft);
}

code {
  font-family: var(--mono);
  font-size: 0.86em;
  color: var(--amber-300);
}

.errors {
  margin: 0;
  padding-left: 1.2rem;
  display: flex;
  flex-direction: column;
  gap: 0.15rem;
  font-size: 0.8rem;
  color: var(--danger-300);
}

.actions {
  display: flex;
  gap: 0.5rem;
}

.btn {
  padding: 0.45rem 0.8rem;
  font: inherit;
  font-size: 0.82rem;
  font-weight: 600;
  color: var(--navy-900);
  background: var(--teal-400);
  border: 1px solid var(--teal-400);
  border-radius: var(--radius-sm);
  cursor: pointer;
}

.btn:hover {
  background: var(--teal-300);
}

.help {
  font-size: 0.8rem;
  color: var(--ink-muted);
}

summary {
  cursor: pointer;
  color: var(--teal-300);
  font-weight: 600;
}

.help p {
  margin-top: 0.4rem;
  font-size: 0.8rem;
}
</style>
