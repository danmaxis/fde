/**
 * Typed host-command payloads and their audit resolution. The browser only
 * requests: `POST /simulation/command` is acceptance, and whether the runtime
 * applied or refused a command is decided later and read back from the
 * recorded `command_applied` / `command_rejected` events that cite the
 * acceptance. Nothing here simulates or predicts a domain outcome.
 */
import { boundedInteger, isRecord } from './live'

export const LAB_KINDS = ['standard', 'fuel_shortage', 'fde15'] as const
export type LabKind = typeof LAB_KINDS[number]
export const isLabKind = (value: unknown): value is LabKind =>
  typeof value === 'string' && (LAB_KINDS as readonly string[]).includes(value)

export const STATUS_CHANGES = ['detained', 'released', 'dead'] as const
export type StatusChange = typeof STATUS_CHANGES[number]

export interface InjectPayload {
  readonly kind: 'inject'
  readonly account: number
  readonly resource: number
  readonly amount: number
  readonly cause: string
}
export interface StatusPayload {
  readonly kind: 'status'
  readonly observation: {
    readonly input_id: string
    readonly subject: number
    readonly observed_at: number
    readonly change: StatusChange
    readonly source: 'host'
    readonly proof: string
  }
}
export interface JusticePayload {
  readonly kind: 'justice'
  readonly input: Record<string, unknown>
}
export type HostPayload = InjectPayload | StatusPayload | JusticePayload

export function injectPayload(fields: { account: number; resource: number; amount: number; cause: string }): InjectPayload {
  return { kind: 'inject', account: fields.account, resource: fields.resource, amount: fields.amount, cause: fields.cause }
}

export function statusPayload(fields: { inputId: string; subject: number; observedAt: number; change: StatusChange }): StatusPayload {
  return { kind: 'status', observation: {
    input_id: fields.inputId, subject: fields.subject, observed_at: fields.observedAt,
    change: fields.change, source: 'host', proof: `confirmed:${fields.inputId}`,
  } }
}

export function justicePayload(input: Record<string, unknown>): JusticePayload {
  return { kind: 'justice', input }
}

/** Shape-only check before sending; the server and runtime stay authoritative. */
export function validateHostPayload(payload: unknown): asserts payload is HostPayload {
  if (!isRecord(payload)) throw new Error('Host command payload must be an object')
  if (payload.kind === 'inject') {
    if (!boundedInteger(payload.account, 0, Number.MAX_SAFE_INTEGER) || !boundedInteger(payload.resource, 0, Number.MAX_SAFE_INTEGER))
      throw new Error('Resupply account and resource must be nonnegative integers')
    if (!boundedInteger(payload.amount, 1, Number.MAX_SAFE_INTEGER)) throw new Error('Resupply amount must be a positive scaled integer')
    if (typeof payload.cause !== 'string' || !payload.cause.trim()) throw new Error('Resupply requires a cause')
  } else if (payload.kind === 'status') {
    const o = payload.observation
    if (!isRecord(o) || typeof o.input_id !== 'string' || !o.input_id ||
      !boundedInteger(o.subject, 0, Number.MAX_SAFE_INTEGER) || !boundedInteger(o.observed_at, 0, Number.MAX_SAFE_INTEGER) ||
      !(STATUS_CHANGES as readonly unknown[]).includes(o.change)) throw new Error('Invalid status observation')
  } else if (payload.kind === 'justice') {
    if (!isRecord(payload.input)) throw new Error('Justice input must be a JSON object')
  } else {
    throw new Error('Host command kind must be inject, status or justice')
  }
}

export type JusticeParse = { readonly ok: true; readonly input: Record<string, unknown> } | { readonly ok: false; readonly error: string }

/** The justice box holds the runtime's justice input; only its outer shape is checked here. */
export function parseJusticeInput(text: string): JusticeParse {
  let raw: unknown
  try { raw = JSON.parse(text) } catch { return { ok: false, error: 'Justice input is not valid JSON' } }
  if (!isRecord(raw)) return { ok: false, error: 'Justice input must be a JSON object' }
  if (!isRecord(raw.command) || typeof raw.command.kind !== 'string' || !raw.command.kind)
    return { ok: false, error: 'Justice input needs a command object with a kind' }
  return { ok: true, input: raw }
}

/** What the client remembers about a command the server accepted. */
export type CommandKind = HostPayload['kind'] | 'tuning'
export interface HostCommandRecord {
  readonly requestId: string
  readonly kind: CommandKind
  readonly summary: string
}

export function summarizeHostPayload(payload: HostPayload): string {
  if (payload.kind === 'inject') return `resupply account ${payload.account} resource ${payload.resource} +${payload.amount} scaled (${payload.cause})`
  if (payload.kind === 'status') return `${payload.observation.change} person ${payload.observation.subject} at tick ${payload.observation.observed_at}`
  const command = isRecord(payload.input.command) ? String(payload.input.command.kind) : 'input'
  return `justice ${command} (${String(payload.input.input_id ?? 'unnamed')})`
}

export type HostCommandState = 'accepted' | 'applied' | 'rejected'
export interface HostCommandView {
  readonly requestId: string
  readonly kind: CommandKind
  readonly summary: string
  readonly state: HostCommandState
  /** Server wording of the latest audit event for this command. */
  readonly detail: string
  readonly reason: string | null
  readonly tick: number | null
}

export const HOST_COMMAND_STATE_LABEL: Record<HostCommandState, string> = {
  accepted: 'Accepted — awaiting runtime audit',
  applied: 'Applied by runtime',
  rejected: 'Rejected by runtime',
}

/** Accepted is never rendered as applied; the tick is shown only when audited. */
export function hostCommandStateLabel(command: HostCommandView): string {
  const label = HOST_COMMAND_STATE_LABEL[command.state]
  return command.tick === null ? label : `${label} at tick ${command.tick}`
}

const text = (value: unknown) => typeof value === 'string' ? value : null

/**
 * Join each remembered command to its audit trail. Acceptance is the
 * `command_accepted` event whose `inputs.command_id` is the request ID; the
 * outcome is the `command_applied` / `command_rejected` event citing it. A
 * command with no such outcome yet (or whose acceptance has left the returned
 * event window) stays `accepted`, which is never shown as applied.
 */
export function resolveHostCommands(
  records: readonly HostCommandRecord[],
  events: readonly Record<string, unknown>[],
): HostCommandView[] {
  return records.map((record) => {
    const acceptance = events.find((event) => event.kind === 'command_accepted' &&
      isRecord(event.inputs) && event.inputs.command_id === record.requestId)
    const base = { requestId: record.requestId, kind: record.kind, summary: record.summary }
    if (!acceptance) return { ...base, state: 'accepted', detail: 'Accepted; audit event not in the returned window', reason: null, tick: null }
    const outcome = events.find((event) => (event.kind === 'command_applied' || event.kind === 'command_rejected') &&
      Array.isArray(event.caused_by) && event.caused_by.includes(acceptance.id))
    if (!outcome) {
      return { ...base, state: 'accepted', detail: text(acceptance.message) ?? 'Queued, not yet applied',
        reason: text(acceptance.reason_code), tick: null }
    }
    return { ...base, state: outcome.kind === 'command_applied' ? 'applied' : 'rejected',
      detail: text(outcome.message) ?? '', reason: text(outcome.reason_code),
      tick: typeof outcome.tick === 'number' ? outcome.tick : null }
  })
}
