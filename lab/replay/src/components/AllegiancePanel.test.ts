import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import AllegiancePanel from './AllegiancePanel.vue'

/** Server-rendered markup tests: the Vitest environment has no DOM. */
const world = {
  tick: 60,
  institutions: { organizations: {
    2: { id: 2, name: 'Market' },
    6: { id: 6, name: 'Ring' },
    7: { id: 7, name: 'Crew' },
  } },
  people: {
    3: { id: 3, name: 'Person 3', life: 'alive', relations: { membership: 2, loyalty: 80 } },
    5: { id: 5, name: 'Person 5', life: 'alive', relations: { membership: 2, loyalty: 40, seen: { 3: 30 }, affiliations: [
      { organization: 6, since: 20, secret: true, loyalty: 90, known_to: { 9: 44 } },
      { organization: 7, since: 30, secret: false, loyalty: 10 },
    ] } },
    9: { id: 9, name: 'Person 9', life: 'alive', relations: { membership: null } },
  },
}
const events = [
  { id: 8, kind: 'regime_allegiance', tick: 44, inputs: { acts: [
    { act: 'found_out', tick: 44, person: 5, organization: 6, main: 2, by: 9 },
    { act: 'price_part', tick: 48, person: 5, organization: 2, to: 30, amount: 1500, obligation: 12 },
  ] } },
]
const render = (props: Record<string, unknown>) =>
  renderToString(createSSRApp({ render: () => h(AllegiancePanel, { quantityScale: 1000, ...props } as never) }))
const text = (html: string) => html.replace(/<!--.*?-->/g, '').replace(/<[^>]+>/g, ' ').replace(/\s+/g, ' ')

describe('AllegiancePanel', () => {
  it('lists what was recorded of people of several organizations, in words and with names', async () => {
    const html = text(await render({ world, events }))
    expect(html).toContain('Tick 44 · Person 5 was found out by Person 9 as secretly of Ring (Organization 6)')
    expect(html).toContain('Tick 48 · Person 5 paid 1.500 of the price Market (Organization 2) asks (debt 12)')
  })

  it('tells no saved events apart from none having happened', async () => {
    expect(text(await render({ world, events: [] }))).toContain('No act of people of several organizations was recorded up to here.')
    const unknown = text(await render({ world, events: [], eventsUnknown: true }))
    expect(unknown).toContain('This file saved no such events for this frame: what happened is not known here.')
    expect(unknown).not.toContain('No act of people of several organizations was recorded')
  })

  it('shows, for the person picked, what they know of the others and what they do not', async () => {
    const three = text(await render({ world, events, observer: 3 }))
    expect(three).toContain('What Person 3 knows')
    // The open membership is known, the secret one is not, and the view says so.
    expect(three).toContain('Crew (Organization 7), openly')
    expect(three).toContain('does not know: Ring (Organization 6), in secret')
    expect(three).toContain('takes them to be 30 loyal (they are 40)')
    const nine = text(await render({ world, events, observer: 9 }))
    expect(nine).toContain('Ring (Organization 6), in secret, found out at tick 44')
    expect(nine).not.toContain('does not know')
    expect(nine).toContain('takes them to be 100 loyal (they are 40)')
  })

  it('offers every person to pick and says so when nobody is picked or the world has no people', async () => {
    const html = await render({ world, events })
    for (const id of [3, 5, 9]) expect(html).toContain(`<option value="${id}"`)
    expect(text(html)).toContain('Pick a person to see what they know of the others.')
    expect(text(await render({ world: {}, events }))).toContain('This snapshot records no people: who knows what is not known here.')
  })

  it('says what loyalty has done and still stands, and what it cannot know', async () => {
    const none = { holds: {}, coups: {}, breakaways: {}, breakaway_denials: {}, bent: {}, loyalty_tests: {} }
    expect(text(await render({ world, events, regimeState: none })))
      .toContain('No organization is controlled from inside, founded out of another or plotted against, and no case was bent.')
    const html = text(await render({ world, events, regimeState: { ...none, holds: { 2: { by: 6, since: 20 } } } }))
    expect(html).toContain('Market (Organization 2) is controlled from inside by Ring (Organization 6) since tick 20')
    // Without a regime state this is not known, which is not nothing.
    const unknown = text(await render({ world, events }))
    expect(unknown).toContain('This snapshot gives no regime state: what stands is not known here.')
    expect(unknown).not.toContain('No organization is controlled')
    // An older file with some of it only says which part is missing.
    expect(text(await render({ world, events, regimeState: { holds: {}, coups: {} } })))
      .toContain('Not known here: organizations founded out of another, foundings denied, cases bent, loyalty under trial.')
  })
})
