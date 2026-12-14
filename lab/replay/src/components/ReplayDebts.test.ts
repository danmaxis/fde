import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ReplayDebts from './ReplayDebts.vue'

/** Server-rendered markup tests: the Vitest environment has no DOM. */
const world = {
  tick: 40,
  justice: { cases: { 'debt:5': { subject: 7 } } },
  obligation_journal: {
    obligations: [
      { id: 1, terms: { kind: 'loan', debtor: 6, creditor: 2, resource: 1, principal: 12000, due_at: 12 },
        debtor_owner: { kind: 'person', id: 5 }, creditor_owner: { kind: 'organization', id: 2 },
        created_at: 4, status: 'open', principal_outstanding: 12000, interest_outstanding: 0 },
    ],
    offences: [],
  },
}

async function render(frame: Record<string, unknown>, frames?: Record<string, unknown>[]): Promise<string> {
  return renderToString(createSSRApp({ render: () => h(ReplayDebts, {
    frame: frame as never, quantityScale: 1_000, ...(frames === undefined ? {} : { frames: frames as never }),
  }) }))
}

describe('ReplayDebts', () => {
  it('shows the debts of the frame and who is at large by its saved state', async () => {
    const html = await render({ tick: 40, world, regimeState: { custody: { 'debt:5': { escaped_at: 28, escapes: 1 } } } })
    for (const text of [
      'Debts and recovery', 'Person 5', 'Organization 2', '12.000', '28 ticks late',
      'At large', 'Person 7 · escaped from custody at tick 28 · case debt:5',
      'no runtime event window',
    ]) expect(html).toContain(text)
    expect(html).not.toContain('saved no regime state')
  })

  it('shows the court acts of the events saved up to the frame', async () => {
    const act = (id: number, tick: number, what: string) => ({ id, tick, kind: 'regime_recovery', inputs: {
      prosecuted: [{ obligation: 1, debtor: 7, case: 'debt:5', act: what, tick }] } })
    const frames = [
      { tick: 20, world, events: [act(1, 20, 'detained')] },
      { tick: 40, world, events: [act(2, 28, 'solitary')] },
      { tick: 60, world, events: [act(3, 44, 'paroled')] },
    ]
    const html = await render(frames[1]!, frames)
    for (const text of ['Court cases, as recorded', 'Taken into custody', 'Put in solitary']) expect(html).toContain(text)
    // What a later frame saved is not yet known at this one.
    expect(html).not.toContain('Released on parole')
    expect(html).not.toContain('no runtime event window')
    // One earlier frame without saved events: the story so far is not whole.
    const broken = [{ tick: 20, world }, frames[1]!]
    const partial = await render(frames[1]!, broken)
    expect(partial).toContain('Put in solitary')
    expect(partial).toContain('An earlier frame saved no events')
  })

  it('does not call somebody at large across a gap in what was saved', async () => {
    const escaped = { id: 1, tick: 28, kind: 'regime_recovery', inputs: {
      prosecuted: [{ obligation: 1, debtor: 7, case: 'debt:5', act: 'escaped', tick: 28 }] } }
    const first = { tick: 30, world, events: [escaped] }
    // The later frame saved neither events nor regime state: they may have been brought back since.
    const later = { tick: 40, world }
    const gap = await render(later, [first, later])
    expect(gap).not.toContain('escaped from custody at tick 28')
    expect(gap).toContain('Who is at large from custody now is not known here')
    // With events saved all the way, the events tell it.
    const whole = { tick: 40, world, events: [] }
    const told = await render(whole, [first, whole])
    expect(told).toContain('Person 7 · escaped from custody at tick 28 · case debt:5')
    expect(told).not.toContain('Who is at large from custody now is not known here')
  })

  it('shows what was saved of people of several organizations up to the frame, and who knows what in it', async () => {
    const acts = (tick: number, person: number) => ({ id: tick, kind: 'regime_allegiance', tick, inputs: { acts: [
      { act: 'expelled', tick, person, organization: 6, main: 2 },
    ] } })
    const peopled = { ...world, people: { 5: { id: 5, name: 'Person 5', life: 'alive', relations: { membership: 2 } } } }
    const early = { tick: 20, world: peopled, events: [acts(20, 5)] }
    const late = { tick: 40, world: peopled, events: [acts(36, 8)] }
    const frames = [early, late]
    const html = await render(late, frames)
    expect(html).toContain('People of several organizations')
    expect(html).toContain('Tick 20 · Organization 2 expelled Person 5 for being of Organization 6')
    expect(html).toContain('Tick 36 · Organization 2 expelled Person 8 for being of Organization 6')
    expect(html).toContain('Who knows what')
    expect(html).toContain('<option value="5"')
    // The first frame alone does not tell what came later.
    expect(await render(early, frames)).not.toContain('Person 8')
    // Without events saved all the way, an empty list is unknown.
    const unsaved = { tick: 20, world: peopled }
    const after = { tick: 40, world: peopled, events: [] }
    expect(await render(after, [unsaved, after])).toContain('This file saved no such events for this frame')
    expect(await render(unsaved, [unsaved, after])).toContain('This file saved no such events for this frame')
  })

  it('says so where the file saved no regime state', async () => {
    const html = await render({ tick: 40, world })
    expect(html).toContain('Person 5')
    expect(html).toContain('saved no regime state')
  })
})
