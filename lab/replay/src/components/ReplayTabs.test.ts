import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ReplayTabs from './ReplayTabs.vue'
import type { ReplayTab } from '../model/replayShell'

async function render(tab: ReplayTab) {
  return renderToString(createSSRApp({ render: () => h(ReplayTabs, { tab }) }))
}

describe('ReplayTabs', () => {
  it('renders the six recorded-data tabs with their shortcut digits', async () => {
    const html = await render('overview')
    for (const name of ['Overview', 'Accounts', 'Inspector', 'Scheduled work', 'Evidence', 'Map']) {
      expect(html, `tab named ${name}`).toContain(name)
    }
    const labels = [...html.matchAll(/class="tabs__tab"[^>]*>\s*([^<]+?)\s*<span class="tabs__key"/g)]
      .map((match) => (match[1] ?? '').trim())
    expect(labels).toEqual(['Overview', 'Accounts', 'Inspector', 'Scheduled work', 'Evidence', 'Map'])
    expect(html).not.toContain('Debug')
  })

  it('puts the map last with digit 6', async () => {
    const html = await render('overview')
    expect(html).toMatch(/id="tab-map"[\s\S]*?<span class="tabs__key"[^>]*>6<\/span>/)
  })

  it('announces only the active tab and points it at its panel', async () => {
    const html = await render('accounts')
    expect((html.match(/aria-selected="true"/g) ?? []).length).toBe(1)
    expect(html).toContain('id="tab-accounts"')
    expect(html).toContain('aria-controls="panel-accounts"')
    expect(html).toContain('aria-selected="true"')
    expect(html).toContain('id="tab-overview"')
    expect(html).toContain('aria-selected="false"')
  })

  it('maps the active map tab to its panel', async () => {
    const html = await render('map')
    expect(html).toContain('id="tab-map"')
    expect(html).toContain('aria-controls="panel-map"')
  })

  it('advertises the 1–6 shortcuts, not the live shell\'s 1–7', async () => {
    const html = await render('overview')
    expect(html).toContain('Press 1–6 to switch tabs')
    expect(html).not.toContain('1–7')
  })
})
