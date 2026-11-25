# Worker report — `ui-configuration-form` (slice 10b)

## Summary

Implemented the Stage 2 configuration editing form: a typed `scenario.configuration` trust
boundary, pure draft/pointer/validation/revision helpers, the three audited host-command
payloads, two new laboratory kinds, a `ConfigurationTab` wired beside "Scenario tuning", and
tests for every behaviour. No server, crate, documentation, script or dependency file was
touched. Changes are uncommitted in the worktree, as requested.

## Changed files

Modified:

- `lab/replay/src/model/live.ts` — `LiveConfiguration` / `ConfigurationMetadata` /
  `ConfigurationSection` / `ConfigurationParameter` types and strict shape/range parsing;
  the member stays optional so older snapshots still load.
- `lab/replay/src/model/live.test.ts` — absent-member, happy-path, undeclared-section and
  21 malformed-configuration cases.
- `lab/replay/src/model/hostCommands.ts` — `set_travel_policy`, `set_planner`, `set_prices`
  payloads; `isConfigurationCommandKind`; shape-only validation; summaries;
  `daily_life_planner` / `daily_life_regional` in `LAB_KINDS`.
- `lab/replay/src/model/hostCommands.test.ts` — kind advertisement, payload validation,
  refusal before POST, exact wire body, summaries.
- `lab/replay/src/model/testFixture.ts` — additive `liveConfigurationFixture()` and
  `undeclaredLiveConfigurationFixture()`; existing replay fixtures unchanged.
- `lab/replay/src/components/LiveSimulation.vue` — new `<details class="group">` and
  `submitConfiguration` using the existing `client.command` path.
- `lab/replay/src/components/LiveRuntimeMenu.test.ts` — planner/regional kinds test.

New:

- `lab/replay/src/model/configuration.ts` — JSON-pointer read/set on deep copies, parameter
  validation and text parsing (quantities via `model/quantity.ts`), draft/diff, rebase
  signature, section configuration lookup, price multipliers, revision payload.
- `lab/replay/src/model/configuration.test.ts` — 23 tests.
- `lab/replay/src/components/ConfigurationTab.vue` — the form.
- `lab/replay/src/components/ConfigurationTab.test.ts` — 10 SSR markup/audit tests.

`lab/replay/src/model/liveClient.ts`, `lab/replay/src/styles.css` and `lab/replay/package.json`
needed no change: the client's `command`/`validateHostPayload` path already carries the new
payloads, and the component's styles are scoped in the same visual language as `TuningTab.vue`.

## Test-first evidence

### RED

**`live.ts` configuration parsing** (tests written before the parser; HEAD `live.ts` restored
temporarily to observe the failure, then restored from a saved copy):

```text
 FAIL  src/model/live.test.ts > typed Stage 2 scenario configuration > rejects a malformed present configuration instead of treating it as absent: metadata schema 2
 FAIL  src/model/live.test.ts > typed Stage 2 scenario configuration > rejects a malformed present configuration instead of treating it as absent: duplicate section id
 FAIL  src/model/live.test.ts > typed Stage 2 scenario configuration > rejects a malformed present configuration instead of treating it as absent: relative pointer
 FAIL  src/model/live.test.ts > typed Stage 2 scenario configuration > rejects a malformed present configuration instead of treating it as absent: unknown type
 ... (18 named cases)
AssertionError: expected true to be false // Object.is equality
 Test Files  1 failed (1)
      Tests  18 failed | 73 passed (91)
```

The positive tests (`configuration` parsed, undeclared section, absent member) passed against
HEAD as expected: the old parser returned the raw scenario without a typed member.

**`hostCommands.ts` revisions and kinds** (HEAD `hostCommands.ts` restored temporarily):

```text
 FAIL  src/components/LiveRuntimeMenu.test.ts > LiveRuntimeMenu > offers the planner and regional laboratory kinds
AssertionError: expected '<section aria-labelledby="runtime-tit…' to contain 'daily_life_planner'
 FAIL  src/model/hostCommands.test.ts > audited configuration revisions > advertises the planner and regional laboratory kinds
AssertionError: expected [ 'standard', 'fuel_shortage', …(2) ] to include 'daily_life_planner'
 FAIL  src/model/hostCommands.test.ts > audited configuration revisions > recognizes only the three configuration commands for the configuration view
TypeError: isConfigurationCommandKind is not a function
 FAIL  src/model/hostCommands.test.ts > audited configuration revisions > accepts the three typed payloads and summarizes the requested revision
AssertionError: expected [Function] to not throw an error but 'Error: Host command kind must be inje…' was thrown
"Error: Host command kind must be inject, status, justice, route, start_travel or supported contract"
 FAIL  src/model/hostCommands.test.ts > audited configuration revisions > sends a configuration revision through the existing command route
Error: Host command kind must be inject, status, justice, route, start_travel or supported contract
 Test Files  2 failed (2)
      Tests  5 failed | 31 passed (36)
```

**`configuration.ts` / `ConfigurationTab.vue`** (new files temporarily absent):

```text
 FAIL  src/model/configuration.test.ts [ src/model/configuration.test.ts ]
Error: Cannot find module './configuration' imported from .../src/model/configuration.test.ts
 Test Files  1 failed (1)
      Tests  no tests

 FAIL  src/components/ConfigurationTab.test.ts [ src/components/ConfigurationTab.test.ts ]
Error: Cannot find module './ConfigurationTab.vue' imported from .../src/components/ConfigurationTab.test.ts
 Test Files  1 failed (1)
      Tests  no tests
```

**Rebase trigger** (added after the first pass; export present only after the test):

```text
 FAIL  src/model/configuration.test.ts > rebase trigger > changes only when a section revision or live value changes
 Test Files  1 failed (1)
      Tests  1 failed | 22 passed (23)
```

### GREEN (targeted)

```text
 ✓ src/model/configuration.test.ts (23 tests)
 ✓ src/components/ConfigurationTab.test.ts (10 tests)
 ✓ src/model/live.test.ts (91 tests)
 ✓ src/model/hostCommands.test.ts (30 tests)
 ✓ src/components/LiveRuntimeMenu.test.ts (6 tests)
 Test Files  5 passed (5)
      Tests  160 passed (160)
```

The same files pass after the final hardening pass (unsigned integer drafts, quantity zero
bound display, submit guard, shared rebase signature).

## Final verification (`lab/replay`)

```text
$ npm ci
added 72 packages ... found 0 vulnerabilities

$ npm test
 Test Files  66 passed (66)
      Tests  880 passed | 2 skipped (882)

$ npm run typecheck
> vue-tsc --noEmit          # exit 0, no diagnostics

$ npm run build
> vue-tsc --noEmit && vite build
✓ 173 modules transformed.
dist/assets/index-CGPgjZHZ.css     89.04 kB │ gzip:  13.66 kB
dist/assets/index-CKzlOmqG.js     472.34 kB │ gzip: 142.43 kB
✓ built in 972ms
```

The pre-existing Vite chunk-size warning remains (Phaser bundle); it is unrelated and was not
introduced here. Smoke scripts were not run (they need a running server, per the brief).

## Decisions

1. **Metadata is the only source of names, bounds and choices.** The only numbers hard-coded
   in the form are wire semantics: the next revision is `section.revision + 1`, a market
   absent from `prices.multipliers` is `100 %`, and the canonical quantity scale (1000) comes
   from `model/quantity.ts`.
2. **Generic section lookup.** The live configuration of a section is
   `configuration[section.id][section.body]` (travel/policy, planner/config, prices/config),
   so the component and model do not hard-code section ids or body member names. The
   revision payload is assembled as `{kind: section.command, revision: N+1, [section.body]:
   fullConfig}`; the three wire command kinds are narrowed to their typed payload union at
   the boundary.
3. **Draft payloads preserve identities.** Every parsed draft value is written by pointer
   onto a deep copy of the live section configuration; accounts, resources, actions, ids,
   versions and opening lanes are copied unchanged. `setJsonPointer` refuses a missing
   container instead of inventing one.
4. **Strict but optional.** A present `scenario.configuration` is validated strictly
   (schema version, unique section ids/pointers, declared vs empty, parameter type/value/
   default/bounds/choices, multipliers). Its absence is not an error and never becomes an
   empty configuration.
5. **Quantities are exact.** Inputs show units with three decimals (`formatQuantity`) and
   parse with `parseWholeUnits`, so `8.7 → 8700` and `0.001 → 1` without floating point;
   four decimals, signs, exponents and whitespace are refused.
6. **Rebase, not poll.** The draft resets only when `configurationSignature` changes
   (section id/revision/declared plus live values), so unrelated snapshot polls preserve an
   in-progress edit; a runtime-applied revision rebases the form on the new values.
7. **Acceptance is not application.** The form only emits a payload; `LiveSimulation` sends
   it through the existing `client.command`, and the tab renders `resolveHostCommands`
   results (`accepted` / `applied` / `rejected`) for the three configuration kinds only.
8. **No shared stylesheet additions.** Scoped styles reuse the `TuningTab.vue` tokens and
   layout conventions; `styles.css` needed nothing.
9. **Validation is shape only on the wire path.** A revision must be a positive safe integer,
   carry exactly its one configuration member, and contain safe nonnegative integers; every
   range, relation, identity and domain invariant remains the runtime's decision.

## Known gaps

- The Vitest environment is `node` with no DOM and no `@vue/test-utils`/jsdom (adding
  dependencies was forbidden). Component interactivity (typing an invalid value, seeing the
  pending diff, discarding, rebasing) is therefore covered at the model level
  (`readConfigurationDraft`, `revisionPayload`, `configurationSignature`) plus SSR markup
  tests for structure, types, labels, units/bounds/defaults, multipliers, rules, disabled
  state and the audit list. No browser interaction test was added.
- Parameter labels use the runtime's JSON pointer and group because the metadata carries no
  display name.
- A metadata-only change without a revision bump (not produced by the runtime) would not
  reset the draft; the contract makes revision and live values move together.
- Statuses in the audit list only cover commands accepted in this instance, as the server's
  event window is not complete history.

## Contract change requests

None. The server-side `scenario.configuration` and `set_travel_policy` / `set_planner` /
`set_prices` bodies matched the form as documented in `docs/g07-live-protocol.md`; no server
change is needed.
