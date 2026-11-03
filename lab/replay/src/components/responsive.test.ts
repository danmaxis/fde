import { readFileSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

/**
 * Responsive contract guard.
 *
 * The plan requires no horizontal page scroll from 390 px up. The failures found
 * while measuring were all the same CSS trap: a grid or flex child defaults to
 * `min-width: auto`, so a wide table or a fixed-minimum textarea stretches the
 * page instead of scrolling inside its own box. These tests assert the three
 * specific declarations that fix it, so a later refactor cannot quietly undo
 * them. The pixel measurement itself lives in `scripts/ux-shots.cjs`.
 */
function source(path: string): string {
  return readFileSync(new URL(path, import.meta.url), 'utf8')
}

describe('responsive containment', () => {
  it('lets every live panel shrink inside the shell grid', () => {
    const shell = source('../components/LiveSimulation.vue')
    expect(shell).toContain('.panel-wrap > * { min-width: 0; }')
  })

  it('lets the tuning grid scroll instead of widening the page', () => {
    const tuning = source('../components/TuningTab.vue')
    expect(tuning).toMatch(/\.grid__scroll\s*\{[^}]*overflow-x:\s*auto/)
    expect(tuning).toMatch(/\.grid__scroll\s*\{[^}]*min-width:\s*0/)
  })

  it('keeps the host-command textareas inside the column', () => {
    const host = source('../components/HostControls.vue')
    expect(host).toMatch(/textarea\s*\{[^}]*min-width:\s*0/)
    expect(host).not.toMatch(/textarea\s*\{[^}]*min-width:\s*24rem/)
  })

  it('keeps the tab strip scrollable at phone width', () => {
    const tabs = source('../components/LiveTabs.vue')
    expect(tabs).toMatch(/\.tabs__list\s*\{[^}]*overflow-x:\s*auto/)
    expect(tabs).toMatch(/\.tabs__list\s*\{[^}]*min-width:\s*0/)
  })

  it('keeps the profiler tables inside their own scroller', () => {
    const profiler = source('../components/ProfilerPanel.vue')
    expect(profiler).toMatch(/\.profiler > \*\s*\{\s*min-width:\s*0/)
  })
})

describe('measured after-build heights', () => {
  const metricsPath = '/tmp/opencode/ux-shots/after--metrics.json'
  let records: { viewport: string, tab: string, scrollHeight: number, horizontalOverflow: boolean }[] = []
  try {
    records = JSON.parse(readFileSync(metricsPath, 'utf8'))
  } catch {
    records = []
  }

  // The metrics file is produced by the verification harness, not by `npm test`,
  // so this test is skipped rather than failed on a clean checkout.
  it.skipIf(records.length === 0)('reports no horizontal overflow at 390 px', () => {
    const phone = records.filter((record) => record.viewport === '390x844')
    expect(phone.length).toBeGreaterThan(0)
    expect(phone.every((record) => record.horizontalOverflow === false)).toBe(true)
  })

  it.skipIf(records.length === 0)('keeps every tab shorter than the 35 414 px baseline', () => {
    for (const record of records) {
      expect(record.scrollHeight).toBeLessThan(35_414)
    }
  })
})
