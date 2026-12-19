import { describe, expect, it } from 'vitest'

import {
  configurationSignature,
  initialDraftTexts,
  parameterBoundsText,
  parseParameterText,
  readConfigurationDraft,
  readJsonPointer,
  readPriceMultipliers,
  revisionPayload,
  sectionConfiguration,
  setJsonPointer,
  validateParameterValue,
} from './configuration'
import type {
  ConfigurationParameter,
  ConfigurationSection,
  LiveConfiguration,
} from './live'
import { liveConfigurationFixture } from './testFixture'

/** The server-shaped fixture, viewed through the live parser's own types. */
const configuration = (): LiveConfiguration =>
  liveConfigurationFixture() as unknown as LiveConfiguration

const section = (id: string, value: LiveConfiguration = configuration()): ConfigurationSection => {
  const found = value.metadata.sections.find((candidate) => candidate.id === id)
  if (!found) throw new Error(`missing section ${id}`)
  return found
}

const parameter = (sectionId: string, pointer: string, value: LiveConfiguration = configuration()):
  ConfigurationParameter => {
  const found = section(sectionId, value).parameters.find((candidate) => candidate.pointer === pointer)
  if (!found) throw new Error(`missing parameter ${sectionId}${pointer}`)
  return found
}

const custom = (overrides: Partial<ConfigurationParameter>): ConfigurationParameter => ({
  pointer: '/value',
  group: 'test',
  type: 'integer',
  unit: 'ticks',
  min: 0,
  max: 10,
  value: 5,
  default: 5,
  ...overrides,
} as ConfigurationParameter)

const invalidCustom = (overrides: Partial<ConfigurationParameter>): ConfigurationSection => ({
  id: 'custom',
  command: 'set_planner',
  body: 'config',
  revision: 0,
  declared: true,
  parameters: [custom(overrides)],
  rules: [],
} as ConfigurationSection)

describe('JSON pointers', () => {
  it('reads a decoded pointer through objects and array indices', () => {
    const value = configuration()
    expect(readJsonPointer(value, '')).toBe(value)
    expect(readJsonPointer(value, '/prices/revision')).toBe(2)
    expect(readJsonPointer(value, '/prices/config/markets/1/id')).toBe('market')
    expect(readJsonPointer(value, '/planner/config/lanes/0/funding/reserve')).toBe(0)
    expect(readJsonPointer(value, '/prices/config/markets/99')).toBeUndefined()
    expect(readJsonPointer(value, '/nope')).toBeUndefined()
    expect(readJsonPointer(value, 'prices')).toBeUndefined()
    expect(readJsonPointer(value, '/planner/config/period_ticks/extra')).toBeUndefined()
    expect(readJsonPointer({ 'a/b': 1, 'm~n': 2 }, '/a~1b')).toBe(1)
    expect(readJsonPointer({ 'a/b': 1, 'm~n': 2 }, '/m~0n')).toBe(2)
  })

  it('sets a pointer on a deep copy and never mutates the live snapshot', () => {
    const before = configuration()
    const text = JSON.stringify(before)
    const after = setJsonPointer(before, '/prices/config/markets/1/base_price', 2_500) as any
    expect(after.prices.config.markets[1].base_price).toBe(2_500)
    expect(after.prices.config.markets[0].base_price).toBe(1_000)
    expect(after.prices.config.markets[1].id).toBe('market')
    expect(JSON.stringify(before)).toBe(text)
    expect(readJsonPointer(after, '/planner/config/lanes/0/tier')).toBe('essentials')
    // An array element is replaced, not appended or shifted.
    expect(after.prices.config.markets).toHaveLength(2)
    expect(Object.values(after).some((value) => value === (before as any).prices)).toBe(false)
  })

  it('refuses to invent a missing container or a missing array element', () => {
    const value = configuration()
    expect(() => setJsonPointer(value, '/prices/config/unknown/member', 1)).toThrow()
    expect(() => setJsonPointer(value, '/prices/config/markets/9/base_price', 1)).toThrow()
    expect(() => setJsonPointer(value, 'prices/config/period_ticks', 1)).toThrow()
    expect(() => setJsonPointer(value, '/prices/config/markets/01/id', 'x')).toThrow()
  })
})

describe('parameter validation', () => {
  it('checks integer type, integer-ness and inclusive bounds', () => {
    const p = parameter('travel', '/urgency_threshold')
    expect(validateParameterValue(p, 30)).toBeNull()
    expect(validateParameterValue(p, 2)).toBeNull()
    expect(validateParameterValue(p, 99)).toBeNull()
    expect(validateParameterValue(p, 1)).toContain('2')
    expect(validateParameterValue(p, 100)).toContain('99')
    expect(validateParameterValue(p, 1.5)).not.toBeNull()
    expect(validateParameterValue(p, '30')).not.toBeNull()
    expect(validateParameterValue(p, -1)).not.toBeNull()
    // Every revisable integer is an unsigned count; an absent minimum still refuses a negative.
    const unsigned = custom({ type: 'integer', min: undefined, max: 10, value: 5 })
    expect(validateParameterValue(unsigned, -1)).toContain('nonnegative')
    expect(validateParameterValue(unsigned, 11)).not.toBeNull()
    expect(parameterBoundsText(custom({ type: 'integer', min: 0, max: 10 }))).toBe('0–10')
  })

  it('accepts a negative integer only where the advertised minimum is negative', () => {
    const trait = custom({ type: 'integer', unit: 'trait points', min: -100, max: 100, value: -20, default: -20 })
    expect(validateParameterValue(trait, -60)).toBeNull()
    expect(validateParameterValue(trait, -100)).toBeNull()
    expect(validateParameterValue(trait, 100)).toBeNull()
    expect(validateParameterValue(trait, -101)).toContain('-100–100')
    expect(validateParameterValue(trait, 101)).toContain('-100–100')
    expect(parseParameterText(trait, '-60')).toEqual({ ok: true, value: -60 })
    expect(parseParameterText(trait, '40')).toEqual({ ok: true, value: 40 })
    expect(parseParameterText(trait, '-101').ok).toBe(false)
    expect(parseParameterText(trait, '--5').ok).toBe(false)
    expect(parseParameterText(trait, '-').ok).toBe(false)
    expect(parameterBoundsText(trait)).toBe('-100–100')
    // An unsigned count still refuses a sign.
    expect(parseParameterText(custom({ type: 'integer', min: 0, max: 10 }), '-1').ok).toBe(false)
  })

  it('checks quantities as nonnegative scaled integers with no invented maximum', () => {
    const p = parameter('prices', '/markets/0/base_price')
    expect(validateParameterValue(p, 1_000)).toBeNull()
    expect(validateParameterValue(p, 1)).toBeNull()
    expect(validateParameterValue(p, Number.MAX_SAFE_INTEGER)).toBeNull()
    expect(validateParameterValue(p, 0)).not.toBeNull()
    expect(validateParameterValue(p, -1)).not.toBeNull()
    expect(validateParameterValue(p, 1.5)).not.toBeNull()
    const reserve = parameter('planner', '/lanes/0/funding/reserve')
    expect(validateParameterValue(reserve, 0)).toBeNull()
  })

  it('checks booleans and choices exactly', () => {
    const flag = parameter('travel', '/emergency_override')
    expect(validateParameterValue(flag, true)).toBeNull()
    expect(validateParameterValue(flag, false)).toBeNull()
    expect(validateParameterValue(flag, 'true')).not.toBeNull()
    const tier = parameter('planner', '/lanes/0/tier')
    expect(validateParameterValue(tier, 'essentials')).toBeNull()
    expect(validateParameterValue(tier, 'obligations')).toBeNull()
    expect(validateParameterValue(tier, 'gold')).not.toBeNull()
    expect(validateParameterValue(tier, 1)).not.toBeNull()
  })
})

describe('draft text parsing', () => {
  it('parses integers exactly and refuses signs, spaces and fractions', () => {
    const p = parameter('travel', '/urgency_threshold')
    expect(parseParameterText(p, '40')).toEqual({ ok: true, value: 40 })
    for (const text of ['', ' 4', '4 ', '+4', '-4', '4.0', '1e2', 'abc', '01x'])
      expect(parseParameterText(p, text).ok).toBe(false)
    expect(parseParameterText(p, '100').ok).toBe(false)
  })

  it('converts quantity units to the exact scaled integer with at most three decimals', () => {
    const p = parameter('planner', '/lanes/0/quantity_per_period')
    expect(parseParameterText(p, '4')).toEqual({ ok: true, value: 4_000 })
    expect(parseParameterText(p, '4.000')).toEqual({ ok: true, value: 4_000 })
    expect(parseParameterText(p, '0.001')).toEqual({ ok: true, value: 1 })
    expect(parseParameterText(p, '8.7')).toEqual({ ok: true, value: 8_700 })
    expect(parseParameterText(p, '123.456')).toEqual({ ok: true, value: 123_456 })
    expect(parseParameterText(p, '1.2345').ok).toBe(false)
    expect(parseParameterText(p, '0.000').ok).toBe(false) // below the advertised minimum
    expect(parseParameterText(p, '-1').ok).toBe(false)
    expect(parseParameterText(p, '1e3').ok).toBe(false)
  })

  it('parses booleans and choices from their control values', () => {
    const flag = parameter('travel', '/emergency_override')
    expect(parseParameterText(flag, 'true')).toEqual({ ok: true, value: true })
    expect(parseParameterText(flag, 'false')).toEqual({ ok: true, value: false })
    expect(parseParameterText(flag, 'yes').ok).toBe(false)
    const tier = parameter('planner', '/lanes/0/tier')
    expect(parseParameterText(tier, 'replenishment')).toEqual({ ok: true, value: 'replenishment' })
    expect(parseParameterText(tier, 'gold').ok).toBe(false)
  })

  it('formats quantities in units and integers as recorded', () => {
    expect(parameterBoundsText(parameter('travel', '/urgency_threshold'))).toBe('2–99')
    expect(parameterBoundsText(parameter('prices', '/markets/0/base_price'))).toBe('≥ 0.001')
    expect(parameterBoundsText(parameter('planner', '/lanes/0/funding/reserve'))).toBe('')
    expect(parameterBoundsText(parameter('travel', '/emergency_override'))).toBe('')
    expect(initialDraftTexts(section('travel'))['/emergency_override']).toBe('true')
    expect(initialDraftTexts(section('planner'))['/lanes/0/quantity_per_period']).toBe('4.000')
    expect(initialDraftTexts(section('prices'))['/markets/0/base_price']).toBe('1.000')
    expect(initialDraftTexts(section('prices'))['/period_ticks']).toBe('4')
  })
})

describe('rebase trigger', () => {
  it('changes only when a section revision or live value changes', () => {
    const value = configuration()
    const sections = value.metadata.sections
    const base = configurationSignature(sections)
    expect(configurationSignature(sections)).toBe(base)
    const revised = sections.map((section) => section.id === 'prices' ? { ...section, revision: 3 } : section)
    expect(configurationSignature(revised)).not.toBe(base)
    const moved = sections.map((section) => section.id === 'travel'
      ? { ...section, parameters: section.parameters.map((parameter, index) =>
        index === 0 ? { ...parameter, value: 40 } : parameter) }
      : section)
    expect(configurationSignature(moved)).not.toBe(base)
    const relabelled = sections.map((section) => ({ ...section, rules: [...section.rules, 'rule'] }))
    expect(configurationSignature(relabelled)).toBe(base)
  })
})

describe('draft and diff', () => {
  it('reports no change when every draft equals its live value', () => {
    for (const id of ['travel', 'planner', 'prices']) {
      const view = section(id)
      const draft = readConfigurationDraft(view, initialDraftTexts(view))
      expect(draft.valid).toBe(true)
      expect(draft.changed).toEqual([])
    }
  })

  it('lists each changed parameter with its before and after values', () => {
    const view = section('prices')
    const texts = { ...initialDraftTexts(view), '/markets/1/base_price': '1.250', '/period_ticks': '8' }
    const draft = readConfigurationDraft(view, texts)
    expect(draft.valid).toBe(true)
    expect(draft.changed.map((entry) => entry.parameter.pointer)).toEqual(['/period_ticks', '/markets/1/base_price'])
    expect(draft.changed[0]).toMatchObject({ before: 4, after: 8 })
    expect(draft.changed[1]).toMatchObject({ before: 1_000, after: 1_250 })
  })

  it('marks an invalid draft and blocks it without dropping the valid values', () => {
    const view = section('prices')
    const texts = {
      ...initialDraftTexts(view),
      '/period_ticks': '9',
      '/markets/1/base_price': '0.0001',
      '/markets/0/base_relief': 'invented',
    }
    const draft = readConfigurationDraft(view, texts)
    expect(draft.valid).toBe(false)
    const broken = draft.parameters.find((entry) => entry.parameter.pointer === '/markets/1/base_price')
    expect(broken?.error).not.toBeNull()
    expect(broken?.error).toContain('/markets/1/base_price')
    const good = draft.parameters.find((entry) => entry.parameter.pointer === '/period_ticks')
    expect(good?.error).toBeNull()
    expect(good?.changed).toBe(true)
    // A text for a pointer the runtime did not advertise is not a parameter.
    expect(draft.parameters.some((entry) => entry.parameter.pointer === '/markets/0/base_relief')).toBe(false)
  })

  it('marks boolean and choice changes', () => {
    const travel = section('travel')
    const travelDraft = readConfigurationDraft(travel, {
      ...initialDraftTexts(travel), '/emergency_override': 'false',
    })
    expect(travelDraft.valid).toBe(true)
    expect(travelDraft.changed[0]).toMatchObject({ before: true, after: false })

    const planner = section('planner')
    const plannerDraft = readConfigurationDraft(planner, {
      ...initialDraftTexts(planner), '/lanes/0/tier': 'obligations',
    })
    expect(plannerDraft.valid).toBe(true)
    expect(plannerDraft.changed[0]).toMatchObject({ before: 'essentials', after: 'obligations' })
  })
})

describe('revision payload', () => {
  it('builds the travel revision from metadata and the full live policy', () => {
    const value = configuration()
    const view = section('travel', value)
    const draft = readConfigurationDraft(view, { ...initialDraftTexts(view), '/urgency_threshold': '40' })
    const result = revisionPayload(view, sectionConfiguration(value, view), draft)
    expect(result.ok).toBe(true)
    if (!result.ok) throw new Error(result.error)
    expect(result.payload).toEqual({
      kind: 'set_travel_policy',
      revision: 1,
      policy: {
        version: 1,
        urgency_threshold: 40,
        recovery_target: 60,
        destination_cooldown_ticks: 4,
        emergency_threshold: 10,
        emergency_override: true,
      },
    })
    expect(JSON.stringify(value)).toBe(JSON.stringify(liveConfigurationFixture()))
  })

  it('keeps identities while editing a planner lane quantity', () => {
    const value = configuration()
    const view = section('planner', value)
    const draft = readConfigurationDraft(view, {
      ...initialDraftTexts(view), '/lanes/0/quantity_per_period': '5.250',
    })
    const result = revisionPayload(view, sectionConfiguration(value, view), draft)
    expect(result.ok).toBe(true)
    if (!result.ok) throw new Error(result.error)
    expect(result.payload.kind).toBe('set_planner')
    expect(result.payload.revision).toBe(2)
    const config = (result.payload as { config: any }).config
    expect(config.lanes[0].quantity_per_period).toBe(5_250)
    expect(config.lanes[0].customer).toBe(2)
    expect(config.lanes[0].provider).toBe(1)
    expect(config.lanes[0].escrow).toBe(3)
    expect(config.lanes[0].id).toBe('food')
    expect(config.version).toBe(1)
    expect(config.markets).toBeUndefined()
  })

  it('builds the next prices revision with every market and edited base', () => {
    const value = configuration()
    const view = section('prices', value)
    const draft = readConfigurationDraft(view, {
      ...initialDraftTexts(view), '/markets/0/base_price': '2.500',
    })
    const result = revisionPayload(view, sectionConfiguration(value, view), draft)
    expect(result.ok).toBe(true)
    if (!result.ok) throw new Error(result.error)
    expect(result.payload.kind).toBe('set_prices')
    expect(result.payload.revision).toBe(3)
    const config = (result.payload as { config: any }).config
    expect(config.markets.map((market: any) => market.id)).toEqual(['court', 'market'])
    expect(config.markets[0].base_price).toBe(2_500)
    expect(config.markets[1].base_price).toBe(1_000)
    expect(config.markets[1].stock).toBe(2)
    expect(config.markets[1].bands).toHaveLength(2)
  })

  it('refuses an invalid draft, an unavailable configuration and an unknown command', () => {
    const value = configuration()
    const view = section('travel', value)
    const invalid = readConfigurationDraft(view, { ...initialDraftTexts(view), '/urgency_threshold': '100' })
    expect(revisionPayload(view, sectionConfiguration(value, view), invalid).ok).toBe(false)

    const valid = readConfigurationDraft(view, initialDraftTexts(view))
    expect(revisionPayload(view, null, valid).ok).toBe(false)
    const unknown = { ...view, command: 'set_everything', body: 'config' }
    expect(revisionPayload(unknown, sectionConfiguration(value, view), valid).ok).toBe(false)
    const mismatched = { ...view, command: 'set_planner', body: 'policy' }
    expect(revisionPayload(mismatched, sectionConfiguration(value, view), valid).ok).toBe(false)
  })

  it('reads each section configuration from the snapshot using metadata ids and bodies', () => {
    const value = configuration()
    expect(sectionConfiguration(value, section('travel', value))).toEqual(value.travel.policy)
    expect(sectionConfiguration(value, section('planner', value))).toEqual(value.planner.config)
    expect(sectionConfiguration(value, section('prices', value))).toEqual(value.prices.config)
    const missing = { ...section('travel', value), id: 'absent' }
    expect(sectionConfiguration(value, missing)).toBeUndefined()
  })
})

describe('price multipliers', () => {
  it('shows every declared market, at 100 % when the market has no entry', () => {
    const value = configuration()
    expect(readPriceMultipliers(value, section('prices', value))).toEqual([
      { market: 'court', multiplier: 100 },
      { market: 'market', multiplier: 300 },
    ])
  })

  it('shows nothing for a section without a market multiplier map', () => {
    const value = configuration()
    expect(readPriceMultipliers(value, section('planner', value))).toEqual([])
  })
})

describe('strict parameter shapes used by the parser tests', () => {
  it('keeps integer and quantity bounds distinct', () => {
    const view = invalidCustom({ type: 'quantity', min: 1, max: undefined, value: 1 })
    const draft = readConfigurationDraft(view, { '/value': '0.001' })
    expect(draft.valid).toBe(true)
    expect(parameterBoundsText(view.parameters[0] as ConfigurationParameter)).toBe('≥ 0.001')
  })
})

describe('large quantities', () => {
  // The regional market burns 10,800 food per period at population 30.
  const burn = custom({ type: 'quantity', unit: 'scaled 1/1000', min: 1, max: undefined, value: 10_800_000, default: 10_800_000 })
  const view: ConfigurationSection = {
    id: 'prices', command: 'set_prices', body: 'config', revision: 0, declared: true,
    parameters: [burn], rules: [],
  }

  it('opens a draft whose text is valid input and unchanged', () => {
    const texts = initialDraftTexts(view)
    expect(texts['/value']).toBe('10800.000')
    const draft = readConfigurationDraft(view, texts)
    expect(draft.valid).toBe(true)
    expect(draft.changed).toEqual([])
  })
})

describe('regime revision', () => {
  // Slice 20: the regime table is a fourth section, revised by set_regime.
  const table = {
    version: 1,
    period_ticks: 4,
    employers: [{
      id: 'market', account: 2, resource: 1, payroll_per_period: 4_000,
      measures: [],
      work_bound: { positions: 8, reserve_draw_per_period: 2_000, reserve_floor: 64_000, over_limit: { kind: 'refuse' } },
    }],
  }
  const view: ConfigurationSection = {
    id: 'regime', command: 'set_regime', body: 'config', revision: 2, declared: true,
    parameters: [{
      pointer: '/employers/0/work_bound/positions', group: 'employer market', type: 'integer',
      unit: 'paid jobs per period', min: 0, max: 10_000, value: 8, default: 8,
    }],
    rules: [],
  }
  const value = { ...configuration(), regime: { revision: 2, config: table } } as unknown as LiveConfiguration

  it('reads the live table from the snapshot', () => {
    expect(sectionConfiguration(value, view)).toEqual(table)
  })

  it('builds the next regime revision with identities copied unchanged', () => {
    const draft = readConfigurationDraft(view, {
      ...initialDraftTexts(view), '/employers/0/work_bound/positions': '3',
    })
    const result = revisionPayload(view, sectionConfiguration(value, view), draft)
    expect(result.ok).toBe(true)
    if (!result.ok) throw new Error(result.error)
    expect(result.payload.kind).toBe('set_regime')
    expect(result.payload.revision).toBe(3)
    const config = (result.payload as { config: any }).config
    expect(config.employers[0].work_bound.positions).toBe(3)
    expect(config.employers[0].work_bound.over_limit).toEqual({ kind: 'refuse' })
    expect(config.employers[0].account).toBe(2)
    expect(config.employers[0].id).toBe('market')
  })
})
