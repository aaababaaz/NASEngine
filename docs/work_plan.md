# NAS Engine Work Plan

## Current Status (2026-02-17)
### Green builds / tests
- Rust: `cargo test` ✅
- Runner: `cd nas-runner && npm run test:node` ✅, `npm run test:browser` ✅
- Live (CDP): `cd nas-runner && NAS_LIVE_ROLE=assistant NAS_EMIT_RELOAD=1 NAS_LIVE_TIMEOUT_MS=60000 npm run test:live` ✅ (requires a browser launched with a remote debug port)

### Implemented baseline (v1.5 direction)
- Engine is **stateless**: execute script against JSON state; state is passed in/out (see `docs/design_v1.4.md`).
- Build metadata is surfaced end-to-end: Rust + WASM JSON + runner variables (`nas_engine.build_id` detects stale bundles).
- Tables are **JSON array-of-objects**; table-ness is declared via schema. Legacy `{"__type":"table","fields","rows"}` is treated as a normal object (no migration/projection).
- Condition paths: `AND/OR` (`&&/||`) + parentheses; UTF-8 paths; **0-match emits trace warning and is a no-op** (skips validation).
- Dynamic columns: matched conditional assigns create missing columns (NoSQL style); optional trace warning via `__nas__.settings.table.warn_dynamic_column = true`.
- Deep updates are strict: only create containers on `null/missing`; error if an intermediate is a non-container (`a.b = 2` then `a.b.c = ...`).
- Reporting: primary report is `=== Annotated Script ===` (line-by-line “graded” script with ✓/⚠/✗/- prefixes and injected schema/diff/error notes above lines; keeps original inline `// ...` comments). Ariadne details are appended as `=== Ariadne Error Report ===`. Parse errors still include the last valid `=== Current State ===`. `__nas__.settings.report.format` supports `"jsonc" | "toon" | "nas"`; TOON supports schema-driven field order + `report.annotate` + `toon.force_tabular_arrays`.
- `ExecutionOutput.final_state` is always present (no `Option<State>`), simplifying consumers and ensuring reports always have a last-known state.
- Runner: executes all ```nas fences inside `<UpdateVariable>...</UpdateVariable>`; otherwise executes only the **last** ```nas fence. Swipe/regenerate rolls **chat vars** back to the last executed snapshot before the assistant message (prevents “future info” but preserves `nas_report`). `nas_output` is a user-view dump (hides `__nas__`), while `nas_meta_info` exposes `__nas__` (schema/settings) for prompt injection. `MESSAGE_SWIPED` / `MESSAGE_EDITED` replay forward from the changed message to keep later `__nas_state__` chains consistent.

### Toolchain note
- `wasm-bindgen-cli` must match the crate (`wasm-bindgen = 0.2.108`); `nas-wasm-bridge/pkg/` and `nas-runner/dist/` are generated (do not hand-edit; rebuild via the commands below).

## Specs & Patches (source of truth)
- `docs/spec_v1.4.md`: base language spec (NAS core + schema).
- `docs/NAS_with_NoSQL.md`: Table / conditional path semantics + examples (may contain v1.5 deltas).
- `docs/TOON.md`: TOON format reference (used by `report.format = "toon"`).
- `docs/patch_v1.5.md`: v1.5 draft patch notes (records deltas + open questions).
- `docs/error_report_spec_v1.5.md`: v1.5 error/reporting spec (Annotated Script + Ariadne appendix).
- `docs/error_report_demo.md`: sample outputs for error-report UX iteration.
- `docs/settings.template.nas`: exhaustive, commented template for `__nas__.settings.*` (copy/paste presets).
- `docs/nas_runner_notes.md`: runner-specific dev notes (swipe/regenerate rollback; swipe/edit replay).

## Core Assumptions (LLM Runtime)
- The NAS “current” state is always the latest state and is placed at the end of the LLM’s message sequence by the host framework.
- The host framework guarantees there is exactly **one** current NAS state instance in-context (no stale snapshots, no merge/rebase of multiple state versions inside NAS).

## System Settings (`__nas__.settings`)
- `__nas__.settings.transaction_atomic_mode` (bool, default `true`): when `false`, execution becomes non-atomic (continue after errors; collect trace + violations).
- `__nas__.settings.table.warn_dynamic_column` (bool, default `false`): when `true`, conditional updates that create new columns emit a trace warning (typo safety).
- `__nas__.settings.report.*`: report formatting knobs (e.g. `format = "jsonc" | "toon"`, `compact = true|false`, `annotate = true|false`).
- `__nas__.settings.toon.force_tabular_arrays` (bool, default `true`): when `false`, TOON encoder uses strict tabular detection (uniform keys); when `true`, schema-declared tables may be forced into tabular arrays with missing cells rendered as `null`.

## Table / NoSQL Semantics (from TOON-inspired “tabular arrays”)
- **Primary (v1.5 direction, LLM-friendly + stateless):** treat “table” as **JSON array-of-objects** (NoSQL style), and only render it as TOON tabular arrays on output.
- **Type declaration:** table-ness is declared via schema (`__nas__.schema.<path>.__attr.type = "table"`), not via data tags like `__type`.
- Condition paths (e.g. `users[age>18].name = "Adult"`):
  - If **0 rows match**, emit a warning to the trace and treat the statement as a no-op (no validation errors).
  - If rows match, apply schema validation and execute updates/deletes. `+=`/`-=` on table cells follows NAS rules (number arithmetic; array push/remove).
- Condition expression logic operators:
  - `AND` / `&&` (higher precedence), `OR` / `||` (lower precedence).
  - Parentheses grouping: `(cond)`.
  - Field paths allowed: `meta.confidence > 0.8`; unknown field paths error (typo safety); missing fields are not treated as `null`.

## Phase 1: Table Type & Basic Conditions [COMPLETED]
- [x] Lexer support for `@TABLE` and `;`.
- [x] Parser support for `Table` value type.
- [x] AST support for `Table` and `Condition`.
- [x] Engine support for `Table` conditional update (`=`) and delete (`= null`).
- [x] Tests: `tests/nosql_condition_tests.rs` covering lexer, parser, and basic execution.

## Phase 2: Complex Conditions [COMPLETED]
- [x] AST support for `And` / `Or` logical operators.
- [x] Parser support for recursive condition expressions (precedence handling).
- [x] Engine `eval_condition` support for recursive logic evaluation.
- [x] Tests: `tests/nosql_condition_tests.rs` extended with complex scenarios.

## Phase 3: Schema Integration [COMPLETED]
- [x] Engine `exec_add_assign` implementation for Table Row Addition (`+=`).
- [x] Schema validation logic for Row Addition (validating each cell against column schema).
- [x] Schema validation for Table Cell Update (`const` constraints and type checks).
- [x] Tests: `tests/table_schema_tests.rs` verifying type checks, const constraints, and row additions.

## Phase 3.5: Robustness & Edge Cases [COMPLETED]
- [x] Lexer support for `#` and `/` in identifiers.
- [x] "Path DSL" Parser: exact whitespace reconstruction for unquoted paths.
- [x] Fix unicode path handling (split by lexer, joined by parser or kept split if appropriate).
- [x] Tests: `tests/parser_path_edge_cases.rs` for edge cases (`神圣#光辉`, spacing).

## Phase 4: Optimization & Refinement [IN PROGRESS]
- [x] Clean up of legacy tests and warnings (Lifetime warnings).
- [x] Condition 0-match warning behavior (LLM-facing trace signal).
- [x] Embed engine build metadata (git/version) and surface it to JS runner as `nas_engine`.
- [ ] Optimization for large table queries (indexing).
- [x] LLM-facing report UX: `=== Annotated Script ===` replaces “Execution Trace”; keeps Ariadne details as an appendix.
- [ ] Decide whether Annotated Script should have a structured form (export/replay) and how it relates to NAS dump (`report.format = "nas"`).

## v1.5 Decisions (keep aligned with LLM ergonomics)
- Schema shape: canonical A (`__nas__.schema.users.age.__attr...`); engine also tolerates B (`__attr.fields.*`) as compatibility.
- Missing column on matched conditional assign: dynamically create the column (NoSQL style); optional trace warning via `__nas__.settings.table.warn_dynamic_column = true`.
- Condition paths: allow deep updates (e.g. `mem[key="k"].meta.confidence = 0.9`) and multiple `[...]` segments for nested tables; 0-match emits a trace warning and skips validation.
- `@TABLE` creation auto-writes schema: when assigning a table via `@TABLE{...}`, ensure `__nas__.schema.<path>.__attr.type = "table"` (and `__attr.fields_order` if absent).
- Deep update strictness: `create-or-update` only creates containers on `null/missing`; existing non-container intermediates (e.g. `a.b = 2` then `a.b.c = ...`) must error.

## Schema Completeness (spec v1.4 alignment) [COMPLETED]
- [x] Recursive schema validation for object/array/table sub-structures.
- [x] `required` missing checks at block end and script end (**critical errors**; add violations and surface as `✗` in Annotated Script).

## TODO (Docs & Validation)
- Reconcile doc wording for table schema shape (A vs B) and missing-column behavior; keep `docs/patch_v1.5.md` as the delta log until spec is updated.
- Check formatted output end-to-end (not just tests): `__nas__.settings.report.format = "toon" | "nas"` and `compact` option; confirm CLI + wasm bridge behavior.
- Add a small “LLM ergonomics” note: dynamic column warning toggle (`__nas__.settings.table.warn_dynamic_column`) and multi-`[...]` nested table updates.

## TODO (Table Representation & TOON Tabular Arrays)
- [x] Prefer **array-of-objects** for tables in state (NoSQL style): `npcs = [{"id":1,"name":"Guard","hp":100}, ...]`.
- [x] TOON renders array-of-objects as tabular arrays (`key[N]{fields}: ...`) when rows are homogeneous and fields are primitive (see `tests/toon_output_tests.rs`).
- [x] Remove legacy `{"__type":"table","fields","rows"}` table handling from engine + formatters; treat it as a normal object everywhere.
- [x] Field order for tabular rendering: prefer schema-defined order (if available) before encounter order; document fallback behavior for missing fields / heterogeneous rows.
- [x] `+=` row-add supports object rows and positional rows; for empty tables, positional rows require schema-provided field order.
- [x] Empty-table positional `+= [..]` derives field order from schema (priority: `fields_order` > `__attr.fields` > canonical A direct children).
- [x] Update docs: `docs/NAS_with_NoSQL.md` describes array-of-objects + schema-typed tables; legacy internal JSON is no longer described as a table representation.

## TODO (Parser & Reporting UX)
- Parser: **do not** add multi-line value literals (keep `\\n` as a hard statement separator per spec). Instead:
  - Document the canonical pattern for complex structures: use blocks (`path:` + indented `field = ...`) rather than multi-line `{...}` / `[...]`.
  - [x] Add a targeted parse error/help for the common mistake `foo = {\\n ...` (hint to use blocks; warns that `//` inside literals is unsupported).
- Reporting:
  - [x] Parse errors still show a usable “current state” (last valid state) rather than `=== Current State (Unavailable) ===` (regression test added).
- Tests:
  - [x] Multiline literal produces helpful parse error + hint.
  - [x] Report includes `=== Current State ===` even when parsing fails.
  - [ ] JSONC schema `description` injection for deeper nested paths (expand coverage as needed).
- Runner:
  - [x] Parse errors include `nas_error.violations[*].source_line` (useful for UI/debug).

## Runner Integration Testing (JS-Slash-Runner / NAS-WASM) [IN PROGRESS]

### Goal
- Validate `nas-runner/dist/nas_runner.bundle.js` in an environment that matches JS-Slash-Runner’s **script iframe** bootstrap path (especially `predefine.js` binding + event wiring), and assert that message/chat variables are updated correctly (e.g. `__nas_state__` JSON written to message vars).

### Event + Parsing Contract (runner-side)
- JS-Slash-Runner emits **different events by role**: user inserts typically trigger `MESSAGE_SENT`, assistant inserts trigger `MESSAGE_RECEIVED`. NAS runner must handle both (plus `MESSAGE_SWIPED` / `MESSAGE_EDITED`).
- Prompt-time rollback (swipe/regenerate correctness):
  - On `tavern_events.GENERATE_BEFORE_COMBINE_PROMPTS` (and fallback `tavern_events.GENERATION_STARTED`), roll chat vars back to the last **executed snapshot** (state + report/error/diff) **before** the assistant message being regenerated, to avoid leaking “future info” while still preserving the last valid `nas_report`.
- NAS script extraction:
  - Preferred: execute all ```nas fences **inside** `<UpdateVariable>...</UpdateVariable>` blocks.
  - Fallback: if no `<UpdateVariable>` exists, execute **only the last** ```nas fence (avoid “draft/thinking” earlier fences).

### Implemented So Far
- **Node “contract” harness (fast smoke test):**
  - `nas-runner/node_tests/mock_js_slash_runner_env.mjs`: minimal mocks for `eventOn`, `tavern_events`, `getChatMessages`, `updateVariablesWith`, lorebook APIs, `toastr`, `atob`, and ESM loading for the bundle.
  - `nas-runner/node_tests/nas_runner_integration.test.mjs`: covers role events (`MESSAGE_SENT`/`MESSAGE_RECEIVED`), `<UpdateVariable>` parsing rules, multi-message propagation, swipe/regeneration rollback, and asserts `nas_engine.build_id`.
- **Headless Chromium iframe harness (closer to real JS-Slash-Runner):**
  - `nas-runner/browser_tests/nas_runner_iframe_integration.test.mjs`: creates a real `<iframe srcdoc=...>` that runs:
    - `JS-Slash-Runner/src/iframe/parent_jquery.js`
    - `JS-Slash-Runner/src/iframe/predefine.js`
    - then loads `nas-runner/dist/nas_runner.bundle.js` as `<script type="module">`
  - The parent page provides a minimal `TavernHelper._bind` + variables/chat stubs, then triggers `tavern_events` to assert: basic execution, prompt-time rollback (restores last executed snapshot; avoids “future info”), and `MESSAGE_SWIPED` writes to the new swipe slot.
  - Note: this test expects a local JS-Slash-Runner checkout at `../JS-Slash-Runner` (it is ignored by this repo); if missing, the test is skipped.
- **CDP “live browser” driver (E2E in real SillyTavern UI):**
  - `nas-runner/dev_tools/live_test_driver.mjs`: attaches to a running SillyTavern tab and inserts a message, then asserts `__nas_state__` + `nas_engine` writes via `TavernHelper`.

### Commands
- Rebuild WASM `pkg/` (preferred):
  - `cd nas-wasm-bridge && wasm-pack build --target web` (if `wasm-pack` is not on `PATH`, use `$HOME/.cargo/bin/wasm-pack`)
- Manual rebuild (no `wasm-pack`):
  - `cargo build -p nas-wasm-bridge --target wasm32-unknown-unknown --release`
  - `wasm-bindgen --target web --out-dir nas-wasm-bridge/pkg --out-name nas_wasm_bridge target/wasm32-unknown-unknown/release/nas_wasm_bridge.wasm`
- Build runner bundle: `cd nas-runner && node build.js`
- Node tests: `cd nas-runner && npm run test:node`
- Browser tests: `cd nas-runner && npm run test:browser` (needs Chromium; override via `CHROMIUM_PATH=/path/to/chromium`)
- Dev listener + static bundle server (for “live browser” workflow): `cd nas-runner && npm run dev:runner`
  - By default also watches sources and re-runs `build.js` (set `NAS_DEV_NO_REBUILD=1` to disable).
- Live browser E2E (attach to an already-open SillyTavern tab via CDP): `cd nas-runner && NAS_LIVE_ROLE=assistant npm run test:live`

### Remote Debug (CDP) Setup
- You must launch the browser with a remote debug port, then open SillyTavern in **that** browser profile:
  - Linux (Chromium): `chromium --remote-debugging-port=9222 --user-data-dir=/tmp/nas-cdp --no-first-run --no-default-browser-check`
  - macOS (Chrome): `"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" --remote-debugging-port=9222 --user-data-dir=/tmp/nas-cdp`
  - Windows (Chrome, PowerShell): `chrome.exe --remote-debugging-port=9222 --user-data-dir=%TEMP%\\nas-cdp`
- Verify CDP is up: open `http://127.0.0.1:9222/json/version` in a normal browser.
- Useful `test:live` env vars:
  - `NAS_CDP_URL` (default `http://127.0.0.1:9222`), `NAS_PAGE_URL_INCLUDES` (filter tab by URL substring)
  - `NAS_LIVE_TIMEOUT_MS` (increase for slow reloads), `NAS_EMIT_RELOAD=1` (ask listener server to reload iframes), `NAS_CLEANUP=0` (keep inserted message)

### Known Gaps / TODO
- Expand integration test coverage:
  - `[NAS_InitVar]` lorebook schema initialization + merge (`nasSchemas`) path.
  - Verify expected variable naming conventions (`__nas_state__` vs other aliases) against intended JS-Slash-Runner UX.
  - (Optional) Cover `MESSAGE_DELETED` / history rewrite flows if the host starts emitting them.
- Decide “source of truth” for integration tests:
  - Keep Node harness as quick regression smoke test.
  - Treat Chromium iframe harness as the compatibility test for JS-Slash-Runner semantics.
- Optional “live browser” testing approach:
  - Use JS-Slash-Runner “实时监听” (`socket.io`) to reload script iframes on bundle change.
  - Attach an external test driver (via Chrome DevTools protocol) to a running SillyTavern tab to create messages and assert variable writes.
    
