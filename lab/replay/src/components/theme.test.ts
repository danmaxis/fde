import { readFileSync, readdirSync } from 'node:fs'

import { describe, expect, it } from 'vitest'

/**
 * Round-4 theme contract guard.
 *
 * Two rules from the plan, both enforced here so a later edit cannot quietly
 * undo them:
 *
 * 1. A component's `<style>` block uses theme tokens only. A raw hex/rgb/hsl
 *    colour hard-codes one theme's ground, which is exactly how the light theme
 *    ended up with muted text on a dark wash.
 * 2. The tokens themselves carry a readable palette: every ink token is at
 *    least WCAG AA (4.5:1) on every surface token, in both themes, and every
 *    state-chip text token is AA on the chip ground. Tokens are parsed from
 *    `src/styles.css`, so the assertions describe the shipped stylesheet.
 *
 * Part B of round 4 (`ux-replay-shell`) edits its own components in parallel;
 * they are named explicitly below and the coordinator removes that list once
 * both branches are merged.
 */

const STYLES = file('../styles.css')

/** `ux-replay-shell` files for this round: excluded only until the merge. */
const ROUND_4_PART_B_STYLE_FILES = new Set([
  'AppHeader.vue',
  'LoadError.vue',
  'ReplayTimeline.vue',
  'OverviewPanel.vue',
  'AccountsPanel.vue',
  'InspectorPanel.vue',
  'EvidencePanel.vue',
])

/**
 * Part B also adds `Replay*.vue` components that do not exist on this branch
 * yet; the prefix keeps the guard from failing on them after the merge.
 */
function belongsToPartB(name: string): boolean {
  return ROUND_4_PART_B_STYLE_FILES.has(name) || name.startsWith('Replay')
}

/** The component files this branch owns for the theme guard. */
function ownedComponents(): string[] {
  return readdirSync(new URL('.', import.meta.url))
    .filter((name) => name.endsWith('.vue') && !belongsToPartB(name))
    .sort()
}

function file(relative: string): string {
  return readFileSync(new URL(relative, import.meta.url), 'utf8')
}

function styleBlocks(source: string): string[] {
  return [...source.matchAll(/<style\b[^>]*>([\s\S]*?)<\/style>/gi)]
    .map((match) => match[1] ?? '')
}

/** `#abc`, `#aabbcc`, `rgba(...)` and `hsl(...)` are all raw colours here. */
const RAW_COLOUR = /(#[0-9a-fA-F]{3,8}\b|\brgba?\(|\bhsla?\()/i

function rawColourLines(name: string): string[] {
  const offenders: string[] = []
  for (const block of styleBlocks(file(name))) {
    block.split(/\r?\n/).forEach((line, index) => {
      if (RAW_COLOUR.test(line)) offenders.push(`${name}:${index + 1}: ${line.trim()}`)
    })
  }
  return offenders
}

/** The declarations of the block introduced by `selector`. */
function declarationsAfter(css: string, selector: string): Map<string, string> {
  const at = css.indexOf(selector)
  if (at < 0) throw new Error(`styles.css does not define ${selector}`)
  const open = css.indexOf('{', at)
  let depth = 0
  let end = css.length
  for (let index = open; index < css.length; index += 1) {
    const character = css[index]
    if (character === '{') depth += 1
    else if (character === '}') {
      depth -= 1
      if (depth === 0) { end = index; break }
    }
  }
  const body = css.slice(open + 1, end)
  return new Map([...body.matchAll(/(--[\w-]+)\s*:\s*([^;]+);/g)]
    .map((match) => [match[1] as string, (match[2] as string).trim()] as const))
}

function channel(value: number): number {
  const scaled = value / 255
  return scaled <= 0.04045 ? scaled / 12.92 : ((scaled + 0.055) / 1.055) ** 2.4
}

/** Relative luminance of a colour token; hex and `rgb()` are accepted. */
function luminance(token: string, name: string): number {
  const rgb = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(token)
  if (rgb !== null) {
    const digits = rgb[1] as string
    const expanded = digits.length === 3
      ? digits.split('').map((digit) => digit + digit).join('')
      : digits
    const [r, g, b] = [0, 2, 4].map((offset) => parseInt(expanded.slice(offset, offset + 2), 16))
    return 0.2126 * channel(r as number) + 0.7152 * channel(g as number) + 0.0722 * channel(b as number)
  }
  const fn = /^rgba?\(\s*(\d+)\s*,\s*(\d+)\s*,\s*(\d+)/i.exec(token)
  if (fn !== null) {
    const [r, g, b] = [fn[1], fn[2], fn[3]].map((value) => Number(value))
    return 0.2126 * channel(r as number) + 0.7152 * channel(g as number) + 0.0722 * channel(b as number)
  }
  throw new Error(`${name} is not a plain colour token: ${token}`)
}

function contrast(first: string, second: string, labels: string): number {
  const a = luminance(first, `${labels} (${first})`)
  const b = luminance(second, `${labels} (${second})`)
  const [high, low] = a >= b ? [a, b] : [b, a]
  return (high + 0.05) / (low + 0.05)
}

function inkTokens(tokens: Map<string, string>): string[] {
  return ['--ink', '--ink-soft', '--ink-muted'].filter((name) => tokens.has(name))
}

function surfaceTokens(tokens: Map<string, string>): string[] {
  return [...tokens.keys()].filter((name) => name.startsWith('--surface-'))
}

/** The state-chip text tokens; the matching `-line` tokens are borders. */
const STATE_TEXT_TOKENS = ['--state-zero', '--state-unknown', '--state-blocked', '--state-stale']

describe('theme tokens only', () => {
  it('keeps every owned component style block free of raw colours', () => {
    const offenders = ownedComponents().flatMap(rawColourLines)
    expect(offenders).toEqual([])
  })

  it('keeps the shared state chip on a named surface, not a raw ground', () => {
    // The chip's own ground is what the state-token contrast below is measured
    // against, so it must stay a surface token rather than a bare navy value.
    expect(file('StateChip.vue')).toMatch(/\.chip\s*\{[^}]*background:\s*var\(--surface-panel\)/)
  })
})

describe('map canvas palette', () => {
  it('defines every map token the canvas resolves at mount', () => {
    // Phaser cannot read CSS variables; LabTileMap names the tokens in script and
    // fails loudly when one is missing, so the names and styles.css must agree.
    const source = file('LabTileMap.vue')
    const names = [...new Set([...source.matchAll(/'(--map-[\w-]+)'/g)].map((match) => match[1] as string))].sort()
    expect(names.length).toBeGreaterThanOrEqual(17)
    const dark = declarationsAfter(STYLES, ':root {')
    for (const name of names) expect(dark.has(name), `${name} in styles.css`).toBe(true)
  })
})

describe('theme contrast', () => {
  const dark = declarationsAfter(STYLES, ':root {')
  const lightMedia = declarationsAfter(STYLES, "@media (prefers-color-scheme: light)")
  const lightAttribute = declarationsAfter(STYLES, ":root[data-theme='light'] {")

  it('defines the same tokens for the media and attribute light themes', () => {
    // Two light selectors already existed; they must not drift apart.
    expect([...lightAttribute.keys()].sort()).toEqual([...lightMedia.keys()].sort())
  })

  it('defines every colour token in all three theme blocks', () => {
    // Non-colour tokens (font stacks, radii) are inherited and need no light copy.
    const COLOUR_VALUE = /^(#[0-9a-f]{3,8}|rgba?\(|hsla?\()/i
    const colours = [...dark.keys()].filter((name) => COLOUR_VALUE.test(dark.get(name) as string))
    expect(colours.length).toBeGreaterThan(20)
    for (const name of colours) {
      expect(lightMedia.has(name), `${name} in the light media block`).toBe(true)
      expect(lightAttribute.has(name), `${name} in the light attribute block`).toBe(true)
    }
  })

  it('defines the surface tokens the panels layer on', () => {
    for (const tokens of [dark, lightMedia, lightAttribute]) {
      expect(surfaceTokens(tokens).sort()).toEqual([
        '--surface-inset', '--surface-overlay', '--surface-page',
        '--surface-panel', '--surface-raised', '--surface-sunken',
      ])
    }
  })

  const themes = [
    ['dark', dark],
    ['light (media)', lightMedia],
    ['light (attribute)', lightAttribute],
  ] as const
  for (const [theme, tokens] of themes) {
    it(`keeps ink tokens at AA on every surface in the ${theme} theme`, () => {
      const surfaces = surfaceTokens(tokens)
      expect(surfaces.length).toBeGreaterThan(0)
      for (const ink of inkTokens(tokens)) {
        for (const surface of surfaces) {
          const ratio = contrast(tokens.get(ink) as string, tokens.get(surface) as string, `${ink} on ${surface}`)
          expect(ratio, `${ink} on ${surface} in ${theme}`).toBeGreaterThanOrEqual(4.5)
        }
      }
    })

    it(`keeps state-chip text at AA on the chip ground in the ${theme} theme`, () => {
      const ground = tokens.get('--surface-panel') as string
      for (const state of STATE_TEXT_TOKENS) {
        const token = tokens.get(state)
        expect(token, `${state} in ${theme}`).toBeDefined()
        expect(contrast(token as string, ground, state), `${state} in ${theme}`).toBeGreaterThanOrEqual(4.5)
      }
    })
  }
})
