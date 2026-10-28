import { isRecord } from './live'

/** Presentation-only window; never filters the population sent to the engine. */
export function pageCollection(value: unknown, requestedPage: number, size = 50) {
  if (!Number.isSafeInteger(requestedPage) || requestedPage < 0 || !Number.isSafeInteger(size) || size < 1) {
    throw new RangeError('Page and size must be nonnegative/positive safe integers')
  }
  if (!isRecord(value) && !Array.isArray(value)) return undefined
  const entries = Object.entries(value)
  const pages = Math.max(1, Math.ceil(entries.length / size))
  const page = Math.min(requestedPage, pages - 1)
  return { total: entries.length, page, pages, entries: entries.slice(page * size, (page + 1) * size) }
}
