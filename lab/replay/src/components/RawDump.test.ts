import { createSSRApp, h } from 'vue'
import { renderToString } from 'vue/server-renderer'
import { describe, expect, it } from 'vitest'

import RawDump from './RawDump.vue'

/**
 * The Debug tab's collapsed dump: its summary has to be self-describing (name,
 * record count, byte count, Copy) and its content stays in the document, so
 * nothing is removed and everything is one click away.
 */
async function render(props: Record<string, unknown> = {}): Promise<string> {
  const app = createSSRApp({
    render: () => h(RawDump, {
      name: 'Raw recorded events',
      records: 256,
      bytes: 148_372,
      text: '[{"id":1}]',
      ...props,
    }, () => h('pre', { class: 'json' }, '[{"id":1}]')),
  })
  return renderToString(app)
}

describe('RawDump', () => {
  it('starts collapsed and names itself in the summary', async () => {
    const html = await render()
    expect(html).toMatch(/<details[^>]*>/)
    expect(html).not.toMatch(/<details[^>]*\sopen\b/)
    expect(html).toContain('Raw recorded events')
    expect(html).toContain('256 records · 148372 bytes')
  })

  it('offers a Copy button that does not toggle the disclosure', async () => {
    const html = await render()
    const button = /<button[^>]*class="dump__copy"[^>]*>[^<]*<\/button>/.exec(html)
    expect(button, 'copy button').not.toBeNull()
    expect(await render()).toContain('Copy')
  })

  it('keeps the dump content inside the disclosure', async () => {
    const html = await render()
    // SSR escapes the JSON quotes; the record text is still in the document.
    expect(html).toContain('[{&quot;id&quot;:1}]')
    const summary = /<summary[^>]*>([\s\S]*?)<\/summary>/.exec(html)?.[1] ?? ''
    expect(summary).not.toContain('&quot;id&quot;')
  })

  it('says the unit it counts and can be rendered open', async () => {
    const html = await render({ unit: 'sample', records: 1, open: true })
    expect(html).toContain('1 sample · 148372 bytes')
    expect(html).toMatch(/<details[^>]*\sopen\b/)
  })

  it('states bytes only when the dump is not a collection', async () => {
    // A single JSON value has no record count; inventing "1 record" would lie.
    const html = await render({ records: null })
    expect(html).toContain('148372 bytes')
    expect(html).not.toContain('records')
  })
})
