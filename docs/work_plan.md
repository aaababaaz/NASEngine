# NAS Engine Work Plan

## Specs & Patches (source of truth)
- `docs/spec_v1.4.md`: base language spec (NAS core + schema).
- `docs/NAS_with_NoSQL.md`: Table / conditional path semantics + examples (may contain v1.5 deltas).
- `docs/TOON.md`: TOON format reference (used by `report.format = "toon"`).
- `docs/patch_v1.5.md`: v1.5 draft patch notes (records deltas + open questions).

## Core Assumptions (LLM Runtime)
- The NAS “current” state is always the latest state and is placed at the end of the LLM’s message sequence by the host framework.
- The host framework guarantees there is exactly **one** current NAS state instance in-context (no stale snapshots, no merge/rebase of multiple state versions inside NAS).

## System Settings (`__nas__.settings`)
- `__nas__.settings.transaction_atomic_mode` (bool, default `true`): when `false`, execution becomes non-atomic (continue after errors; collect trace + violations).
- `__nas__.settings.report.*`: report formatting knobs (e.g. `format = "jsonc" | "toon"`, `compact = true|false`).

## Table / NoSQL Semantics (from TOON-inspired “tabular arrays”)
- Table internal representation uses `{"__type":"table","fields":[...],"rows":[...]}` and is formatted as TOON tabular arrays when `report.format = "toon"`.
- Condition paths (e.g. `users[age>18].name = "Adult"`):
  - If **0 rows match**, emit a warning to the trace and treat the statement as a no-op (no validation errors).
  - If rows match, apply schema validation and execute updates/deletes. `+=`/`-=` on table cells follows NAS rules (number arithmetic; array push/remove).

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
- [ ] Optimization for large table queries (indexing).
- [ ] Refinement of error messages.

## v1.5 Decisions (keep aligned with LLM ergonomics)
- Schema shape: canonical A (`__nas__.schema.users.age.__attr...`); engine also tolerates B (`__attr.fields.*`) as compatibility.
- Missing column on matched conditional assign: dynamically create the column (NoSQL style); optional trace warning via `__nas__.settings.table.warn_dynamic_column = true`.
- Condition paths: allow deep updates (e.g. `mem[key="k"].meta.confidence = 0.9`) and multiple `[...]` segments for nested tables; 0-match emits a trace warning and skips validation.

## Next Up (Schema Completeness)
- Add `required` missing warnings at block/script end (spec v1.4); decide scope: per context-block vs once at script end.
- Implement recursive schema validation for object/array/table sub-structures (spec v1.4), aligned with LLM incremental writing workflow.

## TODO (Docs & Validation)
- Reconcile doc wording for table schema shape (A vs B) and missing-column behavior; keep `docs/patch_v1.5.md` as the delta log until spec is updated.
- Check TOON output end-to-end (not just tests): `__nas__.settings.report.format = "toon"` and `compact` option; confirm CLI + wasm bridge behavior.
- Add a small “LLM ergonomics” note: dynamic column warning toggle (`__nas__.settings.table.warn_dynamic_column`) and multi-`[...]` nested table updates.
    
