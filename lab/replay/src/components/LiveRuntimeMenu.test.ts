import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import LiveRuntimeMenu from './LiveRuntimeMenu.vue'

/**
 * The Runtime menu owns the one destructive control. It must stay behind the
 * existing confirmation, describe exactly what will be reset, and never submit
 * anything by itself.
 */
async function render(overrides: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(LiveRuntimeMenu, {
      canControl: true, seed: '77', population: '101', kind: '', ...overrides,
    }),
  })
  return renderToString(app)
}

describe('LiveRuntimeMenu', () => {
  it('keeps reset behind a closed menu until the operator opens it', async () => {
    const html = await render()
    expect(html).toContain('Runtime')
    expect(html).not.toContain('Confirm reset')
    expect(html).not.toContain('Reset seed')
  })

  it('renders the reset fields and the confirmation action when opened', async () => {
    const app = createSSRApp({
      render: () => h(LiveRuntimeMenu, {
        canControl: true, seed: '77', population: '101', kind: 'fde15', open: true,
      }),
    })
    const html = await renderToString(app)
    expect(html).toContain('Reset seed (0–4294967295)')
    expect(html).toContain('Reset population')
    expect(html).toContain('Reset laboratory kind')
    expect(html).toContain('Reset…')
  })

  it('states that a reset discards the runtime and is not a replay seek', async () => {
    const app = createSSRApp({
      render: () => h(LiveRuntimeMenu, {
        canControl: true, seed: '7', population: '30', kind: '', open: true, confirming: true,
      }),
    })
    const html = await renderToString(app)
    expect(html).toContain('Discard the current runtime')
    expect(html).toContain('not a replay seek')
    expect(html).toContain('Confirm reset')
    expect(html).toContain('Cancel')
  })

  it('offers the planner and regional laboratory kinds', async () => {
    const html = await render({ open: true })
    expect(html).toContain('daily_life_planner')
    expect(html).toContain('daily_life_regional')
  })

  it('names the chosen laboratory kind in the confirmation', async () => {
    const app = createSSRApp({
      render: () => h(LiveRuntimeMenu, {
        canControl: true, seed: '7', population: '30', kind: 'fde15', open: true, confirming: true,
      }),
    })
    expect(await renderToString(app)).toContain('as fde15')
  })

  it('disables the destructive action without control', async () => {
    const app = createSSRApp({
      render: () => h(LiveRuntimeMenu, {
        canControl: false, seed: '7', population: '30', kind: '', open: true,
      }),
    })
    const html = await renderToString(app)
    expect(html).toMatch(/<button[^>]*disabled[^>]*>Reset…/)
  })
})
