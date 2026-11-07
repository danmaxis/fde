import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import LiveTabs from './LiveTabs.vue'
import LiveTopBar from './LiveTopBar.vue'
import type { LiveTopBarView, ShortcutHint } from '../model/liveChrome'
import type { LiveTab } from '../model/liveView'

/**
 * Server-rendered markup tests for the live shell chrome. The Vitest
 * environment is `node`, so these assert rendered roles, accessible names and
 * disabled states rather than simulated clicks.
 */
const bar: LiveTopBarView = {
  scenarioTitle: 'Laboratory spatial',
  running: false,
  tick: 12,
  stateVersion: 4,
  speed: 3,
  canControl: true,
  pending: false,
  connected: true,
  streamConnected: false,
  stale: false,
  day: null,
  hour: null,
  step: 40,
}

async function renderBar(
  overrides: Partial<LiveTopBarView> = {},
  cursorTick: number | null = null,
): Promise<string> {
  const app = createSSRApp({
    render: () => h(LiveTopBar, { view: { ...bar, ...overrides }, cursorTick }),
  })
  return renderToString(app)
}

describe('LiveTopBar', () => {
  it('shows scenario, tick, running state and connectedness in one banner', async () => {
    const html = await renderBar()
    expect(html).toContain('role="banner"')
    expect(html).toContain('Laboratory spatial')
    expect(html).toContain('Tick')
    expect(html).toContain('12')
    expect(html).toContain('Paused')
    expect(html).toContain('Connected by snapshot')
  })

  it('renders playback as Play when paused and Pause when running', async () => {
    expect(await renderBar()).toContain('Play')
    expect(await renderBar({ running: true })).toContain('Pause')
  })

  it('exposes speed as a 1-20 slider rather than a free number field', async () => {
    const html = await renderBar()
    expect(html).toContain('type="range"')
    expect(html).toContain('min="1"')
    expect(html).toContain('max="20"')
    expect(html).toContain('Speed')
    expect(html).toContain('3 ticks/s')
  })

  it('offers a stepper with +10, +50 and +100 presets', async () => {
    const html = await renderBar()
    // The stepper keeps the documented accessible name the smoke scripts use.
    expect(html).toContain('Ticks (1–100)')
    expect(html).toContain('aria-label="Decrease step ticks"')
    expect(html).toContain('aria-label="Increase step ticks"')
    expect(html).toContain('type="number"')
    for (const preset of ['+10 ticks', '+50 ticks', '+100 ticks']) expect(html).toContain(preset)
    // The primary step keeps its documented accessible name...
    expect(html).toContain('>+N ticks</button>')
    // ...and shows the count it will actually submit beside it.
    expect(html).toContain('→ 40 ticks')
  })

  it('stages a step count without submitting it', async () => {
    // The field emits `update:step` only; `+N ticks` submits the staged count.
    // Typing a count can therefore never advance the simulation on its own.
    const html = await renderBar()
    expect(html).toContain('>+N ticks</button>')
    expect(html).toContain('→ 40 ticks')
    // The fixed presets read as immediate actions and are always enabled.
    expect(html).not.toMatch(/<button[^>]*disabled[^>]*>\+10 ticks/)
  })

  it('disables action controls when the client cannot control or is pending', async () => {
    const html = await renderBar({ canControl: false })
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Play/)
    const pending = await renderBar({ pending: true })
    expect(pending).toMatch(/<button[^>]*disabled[^>]*>Play/)
  })

  it('shows a day and hour only when the snapshot exposes them', async () => {
    expect(await renderBar()).not.toContain('Day')
    const exposed = await renderBar({ day: 2, hour: 7 })
    expect(exposed).toContain('Day')
    expect(exposed).toContain('2')
    expect(exposed).toContain('Hour')
    expect(exposed).toContain('07')
  })

  it('marks a retained snapshot as stale on the bar itself', async () => {
    expect(await renderBar({ stale: true })).toContain('Retained snapshot — stale')
  })

  it('shows the shared tick cursor with a Clear control, or says none is selected', async () => {
    const selected = await renderBar({}, 12)
    expect(selected).toContain('Cursor: tick 12')
    expect(selected).toContain('Clear cursor')
    const none = await renderBar({}, null)
    expect(none).toContain('No tick selected')
    expect(none).not.toContain('Clear cursor')
  })
})

describe('LiveTabs', () => {
  async function renderTabs(tab: LiveTab = 'overview', keys: ShortcutHint = 'below'): Promise<string> {
    const app = createSSRApp({
      render: () => h(LiveTabs, { tab, keys }),
    })
    return renderToString(app)
  }

  it('renders the seven documented tabs with the active one marked', async () => {
    const html = await renderTabs('economy')
    for (const label of ['Overview', 'Map', 'People', 'Economy', 'Institutions', 'Events', 'Debug']) {
      expect(html).toContain(`>${label} <span`)
    }
    expect(html).toContain('aria-selected="true"')
    expect(html).toContain('aria-current="page"')
    expect(html).toContain('role="tablist"')
    // Only the active tab is in the tab order.
    expect(html.match(/tabindex="0"/g)?.length).toBe(1)
  })

  it('names each shortcut key in an accessible description', async () => {
    const html = await renderTabs()
    expect(html).toContain('Press 1–7 to switch tabs')
    expect(html).toContain('space to play or pause')
    expect(html).toContain('period to advance one tick')
    expect(html).toContain('brackets to move the tick cursor')
  })

  it('drops the shortcut hint when the shell reports the pointer is the only input', async () => {
    const html = await renderTabs('map', 'none')
    expect(html).not.toContain('Press 1–7 to switch tabs')
  })
})

describe('LiveTopBar accessible names', () => {
  it('keeps the tick stepper labelled exactly as the documented field', async () => {
    const html = await renderBar()
    // The label is associated by `for`, not by wrapping, so the stepper
    // buttons cannot leak into the accessible name the smoke scripts match.
    expect(html).toContain('for="step-ticks"')
    expect(html).toContain('id="step-ticks"')
    expect(html).toContain('>Ticks (1–100)</label>')
  })

  it('labels the speed slider through the same association pattern', async () => {
    const html = await renderBar()
    expect(html).toContain('for="speed-range"')
    expect(html).toContain('id="speed-range"')
  })
})

describe('LiveTopBar cursor window notice', () => {
  const notice = 'Tick 3 is older than the returned event window (oldest 10)'

  async function renderCursor(
    cursorTick: number | null,
    cursorNotice: string | null = null,
  ): Promise<string> {
    const app = createSSRApp({
      render: () => h(LiveTopBar, { view: bar, cursorTick, cursorNotice }),
    })
    return renderToString(app)
  }

  it('shows the same window notice as the cursor chip', async () => {
    const html = await renderCursor(3, notice)
    // The notice must be the chip's text, not a fallthrough attribute.
    const chip = /<p class="topbar__cursor"[^>]*>([\s\S]*?)<\/p>/.exec(html)?.[1] ?? ''
    expect(chip).toContain(notice)
    expect(chip).toContain('Clear cursor')
  })

  it('keeps the plain tick chip inside the window', async () => {
    const html = await renderCursor(12)
    const chip = /<p class="topbar__cursor"[^>]*>([\s\S]*?)<\/p>/.exec(html)?.[1] ?? ''
    expect(chip).toContain('Cursor: tick 12')
    expect(chip).not.toContain('older than the returned event window')
  })
})

describe('LiveTopBar calendar', () => {
  const calendar = {
    schema_version: 1,
    ticks_per_hour: 1,
    hours_per_day: 24,
    epoch_day: 1,
    epoch_hour: 0,
  }

  async function renderScenario(scenario: unknown, cursorTick: number | null = null): Promise<string> {
    const app = createSSRApp({
      render: () => h(LiveTopBar, { view: bar, scenario, cursorTick }),
    })
    return renderToString(app)
  }

  it('derives "Day D · HH:00" from the snapshot calendar and the current tick', async () => {
    const html = await renderScenario({ id: 'laboratory', title: 'FDE Simulation Lab', calendar })
    // bar.tick is 12: day 1, hour 12 under the MVP calendar.
    expect(html).toContain('Day')
    expect(html).toContain('>1<')
    expect(html).toContain('12:00')
    expect(html).toContain('Hour 12:00')
    expect(html).not.toContain('calendar not recorded')
  })

  it('puts the same clock on the cursor chip for the selected tick', async () => {
    const html = await renderScenario({ id: 'laboratory', title: 'FDE Simulation Lab', calendar }, 30)
    const chip = /<p class="topbar__cursor"[^>]*>([\s\S]*?)<\/p>/.exec(html)?.[1] ?? ''
    expect(chip).toContain('Cursor: tick 30')
    expect(chip).toContain('Day 2 · 06:00')
  })

  it('says "calendar not recorded" instead of guessing a 24-hour day', async () => {
    const html = await renderScenario({ id: 'laboratory', title: 'FDE Simulation Lab' })
    expect(html).toContain('calendar not recorded')
    expect(html).not.toContain('Day')
    const invalid = await renderScenario({
      id: 'laboratory',
      title: 'FDE Simulation Lab',
      calendar: { ...calendar, hours_per_day: 0 },
    })
    expect(invalid).toContain('calendar not recorded')
    expect(invalid).not.toContain('Day')
  })
})
