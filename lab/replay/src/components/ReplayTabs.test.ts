import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import ReplayTabs from './ReplayTabs.vue'

async function render(tab: 'overview' | 'accounts' | 'inspector' | 'scheduled-work' | 'evidence') {
  return renderToString(createSSRApp({ render: () => h(ReplayTabs, { tab }) }))
}

describe('ReplayTabs', () => {
  it('renders the five recorded-data tabs with their shortcut digits', async () => {
    const html = await render('overview')
    for (const name of ['Overview', 'Accounts', 'Inspector', 'Scheduled work', 'Evidence']) {
      expect(html, `tab named ${name}`).toContain(name)
    }
    const labels = [...html.matchAll(/class="tabs__tab"[^>]*>\s*([^<]+?)\s*<span class="tabs__key"/g)]
      .map((match) => (match[1] ?? '').trim())
    expect(labels).toEqual(['Overview', 'Accounts', 'Inspector', 'Scheduled work', 'Evidence'])
    expect(html).not.toContain('Debug')
    expect(html).not.toContain('Map')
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

  it('advertises the 1–5 shortcuts, not the live shell\'s 1–7', async () => {
    const html = await render('overview')
    expect(html).toContain('Press 1–5 to switch tabs')
    expect(html).not.toContain('1–7')
  })
})
