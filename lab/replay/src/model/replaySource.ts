/**
 * Which recorded document the viewer loads, chosen from the URL search only.
 *
 * The default is the shipped `replay.json`. `?replay=lab` selects the recorded
 * laboratory run (`replay-lab.json`). Any other value is an explicit error that
 * names the `replay` parameter: the viewer never silently falls back to a
 * different document than the one the URL asked for. Keeping this pure means
 * the mapping is tested without a browser, a fetch or a filesystem.
 */

export const DEFAULT_REPLAY_FILE = 'replay.json'
export const LAB_REPLAY_FILE = 'replay-lab.json'

export type ReplaySourceResolution =
  | { readonly ok: true; readonly file: string }
  | { readonly ok: false; readonly error: string }

function refusal(values: readonly string[]): ReplaySourceResolution {
  const shown = values.length === 1 ? `"${values[0]}"` : `"${values.join('", "')}"`
  return {
    ok: false,
    error:
      `Unknown replay source ${shown} in the "replay" query parameter; ` +
      `omit it for ${DEFAULT_REPLAY_FILE} or use ?replay=lab`,
  }
}

/** Map a URL search string (with or without `?`) to the replay file to load. */
export function resolveReplaySource(search: string): ReplaySourceResolution {
  const values = new URLSearchParams(search).getAll('replay')
  if (values.length === 0) return { ok: true, file: DEFAULT_REPLAY_FILE }
  if (values.length === 1 && values[0] === 'lab') return { ok: true, file: LAB_REPLAY_FILE }
  return refusal(values)
}
