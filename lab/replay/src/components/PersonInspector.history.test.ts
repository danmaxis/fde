import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import PersonInspector from './PersonInspector.vue'
import { readPersonInspector, type PersonInspectorView } from '../model/personInspector'
import { initialPersonHistory, type PersonHistoryState } from '../model/eventTimelineHistory'

/**
 * Doc 09 §6: the person inspector lists that person's recorded events, paged
 * from the retained history through `actor=`. A page that could not be read is
 * unknown, never an empty history.
 */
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

async function render(history?: PersonHistoryState, view: PersonInspectorView =
  readPersonInspector(world, 4, [])): Promise<string> {
  const app = createSSRApp({
    render: () => h(PersonInspector, { view, quantityScale: 1000, cursorTick: null, events: [], history }),
  })
  return renderToString(app)
}

const recorded: PersonHistoryState = {
  ...initialPersonHistory(4),
  events: [
    { id: 12, tick: 7, kind: 'production_completed', actor: 4, message: 'Ana finished a shift' },
    { id: 18, tick: 9, kind: 'need_relieved', actor: 4, message: 'Ana rested' },
  ],
  total: 30,
  exhausted: false,
}

describe('PersonInspector recorded history', () => {
  it('lists the person\'s recorded events with their real ticks and ids', async () => {
    const html = await render(recorded)
    expect(html).toContain('Recorded history')
    expect(html).toContain('Ana finished a shift')
    expect(html).toContain('Ana rested')
    expect(html).toContain('tick 7 · #12')
    expect(html).toContain('30 recorded events name this person')
  })

  it('offers the first read before any page is loaded', async () => {
    const html = await render(initialPersonHistory(4))
    expect(html).toContain('Load recorded history')
    expect(html).not.toContain('Ana finished a shift')
    expect(html).not.toContain('recorded none')
  })

  it('pages older once a page is loaded and stops at the retained beginning', async () => {
    const html = await render({ ...recorded, exhausted: true })
    expect(html).toContain('Load older events')
    expect(html).toContain('The oldest retained record for this person is shown.')
  })

  it('keeps a failed read unknown instead of empty', async () => {
    const html = await render({ ...initialPersonHistory(4), status: 'failed', error: 'History HTTP 501' })
    expect(html).toContain('could not be read (History HTTP 501)')
    expect(html).toContain('It is unknown,')
    expect(html).not.toContain('recorded none')
  })

  it('says recorded none only when the person really records no event', async () => {
    const html = await render({ ...initialPersonHistory(4), total: 0, exhausted: true })
    expect(html).toContain('No recorded event in the retained history names this person (recorded none).')
  })

  it('offers no history section when the view has no reader or no person', async () => {
    expect(await render()).not.toContain('Recorded history')
    const missing = await render(recorded, readPersonInspector(world, 99, []))
    expect(missing).toContain('Unknown: this snapshot records no person 99')
    expect(missing).not.toContain('Recorded history')
  })
})
