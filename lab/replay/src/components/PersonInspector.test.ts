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

async function render(
  cursorTick: number | null = null,
  events: readonly unknown[] = [],
): Promise<string> {
  const app = createSSRApp({
    render: () => h(PersonInspector, {
      view: readPersonInspector(world, 4, events),
      quantityScale: 1000,
      cursorTick,
      events,
    }),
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

const personEvents = [
  { id: 10, tick: 2, kind: 'production_completed', actor: 4, message: 'Ana finished work' },
  { id: 11, tick: 5, kind: 'decision', actor: 4, message: 'Ana decided' },
  { id: 12, tick: 5, kind: 'decision', actor: 7, message: 'Someone else decided' },
  { id: 13, tick: null, kind: 'decision', actor: 4, message: 'Unknown tick' },
]

describe('PersonInspector at the cursor', () => {
  it('lists the selected person\'s recorded events at the cursor tick', async () => {
    const html = await render(5, personEvents)
    expect(html).toContain('Ana decided')
    expect(html).not.toContain('Someone else decided')
    expect(html).toContain('tick 5')
  })

  it('states that need values are the current snapshot, not the cursor tick', async () => {
    const html = await render(5, personEvents)
    expect(html).toContain('current snapshot')
    expect(html).toContain('not the values at tick 5')
    expect(html).toContain('no per-person history')
  })

  it('says when the cursor is outside the recorded event window', async () => {
    const html = await render(9, personEvents)
    expect(html).toContain('outside the recorded event window')
    expect(html).not.toContain('Ana decided')
  })

  it('never treats an unknown tick as tick zero', async () => {
    const html = await render(0, personEvents)
    expect(html).not.toContain('Unknown tick')
    expect(html).toContain('outside the recorded event window')
  })

  it('keeps the no-cursor state honest', async () => {
    const html = await render(null, personEvents)
    expect(html).toContain('Tick not selected')
    expect(html).not.toContain('Ana decided')
  })

  it('names the oldest returned tick when the cursor predates the event window', async () => {
    const html = await render(0, personEvents)
    expect(html).toContain('is older than the returned event window (oldest 2)')
    // The snapshot carries no older records, so this is unknown, not none.
    expect(html).not.toContain('recorded none')
    expect(html).not.toContain('No event involving this person is recorded')
  })
})
