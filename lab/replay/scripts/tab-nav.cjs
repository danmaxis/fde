/**
 * Tab navigation for the live-mode smoke scripts.
 *
 * The live shell renders one tab at a time (the active tab lives in the URL
 * hash), so a script that asserts on a panel must first open its tab. These
 * helpers only add navigation: they never change an assertion, and they fail
 * loudly if the tab or the disclosure they need is missing.
 */

/** Accessible names of the seven documented tabs (doc 09 §3). */
const TAB_NAMES = ['Overview', 'Map', 'People', 'Economy', 'Institutions', 'Events', 'Debug']

/**
 * Open a live tab and wait until its panel is visible. Returns once the panel
 * has been shown, so a following `click` cannot land on a hidden element.
 */
async function openTab(page, name) {
  if (!TAB_NAMES.includes(name)) throw new Error(`Unknown live tab: ${name}`)
  const tab = page.getByRole('tab', { name, exact: true })
  await tab.waitFor({ state: 'visible', timeout: 15000 })
  await tab.click()
  await page.locator(`#panel-${name.toLowerCase()}`).waitFor({ state: 'visible', timeout: 15000 })
  return tab
}

/**
 * Open a `<details>` disclosure by the text of its summary, and wait until the
 * content it reveals is visible. Used for the collapsible panels inside a tab.
 */
async function openGroup(page, summaryText) {
  const summary = page.locator('summary', { hasText: summaryText }).first()
  await summary.waitFor({ state: 'visible', timeout: 15000 })
  const details = summary.locator('xpath=..')
  const isOpen = await details.evaluate((element) => element.hasAttribute('open'))
  if (!isOpen) await summary.click()
  await details.evaluate((element) => {
    if (!element.hasAttribute('open')) throw new Error('disclosure did not open')
  })
  return details
}

module.exports = { TAB_NAMES, openTab, openGroup }
