/**
 * Size labels for the collapsed Debug dumps.
 *
 * A raw dump stays reachable, but its disclosure says how much it holds before
 * it is opened: the count of records and the UTF-8 byte length of the exact JSON
 * text that is rendered and copied. Everything here is pure, so the summary and
 * the rendered `<pre>` cannot disagree about the size.
 */

/** UTF-8 byte length of the rendered text (`é` is two bytes, one code unit). */
export function dumpBytes(text: string): number {
  return new TextEncoder().encode(text).length
}

/** `256 records · 148372 bytes`; the unit keeps its own plural. */
export function dumpSizeText(records: number, bytes: number, unit = 'record'): string {
  const noun = records === 1 ? unit : `${unit}s`
  return `${records} ${noun} · ${bytes} bytes`
}
