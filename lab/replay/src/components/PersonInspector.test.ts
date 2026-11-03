import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import PersonInspector from './PersonInspector.vue'
import { readPersonInspector } from '../model/personInspector'

/** Server-rendered markup tests: the Vitest environment has no DOM. */
const world = {
  tick: 9,
  people: {
    '4': {
      id: 4, name: 'Ana Silva', life: 'alive', health: 'healthy', legal_status: 'free',
      needs: { satiety: 47, energy: 0, safety: 63, sociability: 37, comfort: 38, wellbeing: 36 },
      relations: { membership: null },
    },
  },
}

async function render(): Promise<string> {
  const app = createSSRApp({
    render: () => h(PersonInspector, { view: readPersonInspector(world, 4, []), quantityScale: 1000, cursorTick: null }),
  })
  return renderToString(app)
}

describe('PersonInspector', () => {
  it('names every need bar visibly, not only for assistive technology', async () => {
    const html = await render()
    const visibleLabels = [...html.matchAll(/<span class="bar__label"[^>]*>([^<]*)<\/span>/g)].map((match) => (match[1] ?? "").trim().toLowerCase())
    for (const need of ['satiety', 'energy', 'safety', 'sociability', 'comfort', 'wellbeing']) {
      expect(visibleLabels.some((label) => label.includes(need)), `visible label for ${need}`).toBe(true)
    }
  })
})
