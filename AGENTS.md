# Repository Guidelines

## Overview

This repo implements **NAS (Natural Action Script)** as a stateless Rust engine that executes NAS scripts against a JSON state, with schema validation and report formatting (JSONC / TOON). It also ships a wasm bridge + JS-Slash-Runner/SillyTavern runner for browser-side usage.

## Project Structure & Module Organization

- `src/`: Rust library + demo CLI.
  - Entry points: `src/lib.rs` (library), `src/main.rs` (demo CLI).
  - Language front-end: `src/lexer.rs`, `src/parser.rs`, `src/ast.rs`, `src/token.rs`.
  - Core execution + state ops: `src/engine/` (`exec.rs`, `ops.rs`, `schema.rs`, `table.rs`, `path.rs`, `diff.rs`, `util.rs`).
  - Output/reporting: `src/reporting.rs` (Ariadne reports + trace), `src/toon.rs` (TOON formatter).
  - Build metadata: `build.rs`, `src/version.rs` (surfaces `nas_engine.build_id` to help detect stale bundles).
- `tests/`: Rust integration tests (`tests/*.rs`) covering parsing, execution, schema rules, reporting/TOON formatting.
- `docs/`: specs + working notes:
  - Base spec: `docs/spec_v1.4.md`
  - Table/NoSQL semantics: `docs/NAS_with_NoSQL.md`
  - TOON reference: `docs/TOON.md`
  - Stateless/architecture notes: `docs/design_v1.4.md`, `docs/architecture_v1.4.md`
  - v1.5 deltas + decisions: `docs/patch_v1.5.md`
  - Current process/TODO: `docs/work_plan.md`
- `nas-wasm-bridge/`: wasm-bindgen bridge crate (generated output: `nas-wasm-bridge/pkg/`).
- `nas-runner/`: JS-Slash-Runner/SillyTavern-side runner + automation tests (generated output: `nas-runner/dist/`).
- `JS-Slash-Runner/`: optional local checkout used by `nas-runner` iframe tests (not committed here).

## Build, Test, and Development Commands

- Rust:
  - `cargo build` / `cargo build --release`: build debug/release.
  - `cargo run`: run the demo CLI (`src/main.rs`).
  - `cargo test`: run all unit + integration tests.
  - `cargo test --test <file_stem>`: run one integration target (e.g. `cargo test --test table_schema_tests`).
  - `cargo fmt`: format (rustfmt).
  - `cargo clippy --all-targets --all-features -- -D warnings`: lint.
- WASM (optional; required by runner):
  - Prefer `cd nas-wasm-bridge && wasm-pack build --target web` (generates `nas-wasm-bridge/pkg/`).
  - Manual (no `wasm-pack`):
    - `cargo build -p nas-wasm-bridge --target wasm32-unknown-unknown --release`
    - `wasm-bindgen --target web --out-dir nas-wasm-bridge/pkg --out-name nas_wasm_bridge target/wasm32-unknown-unknown/release/nas_wasm_bridge.wasm`
  - Keep `wasm-bindgen-cli` aligned with the crate version (`wasm-bindgen = 0.2.108` in `Cargo.toml`).
- Runner/JS (optional):
  - `cd nas-runner && node build.js`: rebuild `dist/nas_runner.bundle.js`.
  - `cd nas-runner && npm run test:node`: Node mock of JS-Slash-Runner contracts (fast smoke tests).
  - `cd nas-runner && npm run test:browser`: headless Chromium iframe bootstrap (predefine.js path).
  - `cd nas-runner && npm run test:live`: attach to a real SillyTavern tab via CDP.
  - Dev loop: `cd nas-runner && npm run dev:runner` (set `NAS_DEV_NO_REBUILD=1` to disable auto rebuilds).

## Coding Style & Naming

- Rust 2021; prefer small modules, explicit error types, minimal diffs.
- Naming: files/modules `snake_case`, types `CamelCase`, functions `snake_case`.
- Don’t edit generated outputs: `target/`, `nas-wasm-bridge/pkg/`, `nas-runner/dist/`.

## Testing Guidelines

- Engine: add regression tests under `tests/` for any semantic change; assert both state (`State::to_json()`) and trace/error/report output.
- Runner: keep runner tests focused on JS-Slash-Runner/SillyTavern behaviors (events, swipe/regeneration, variable writes), not duplicating Rust unit tests.
- Live (CDP) example:
  - Launch: `chromium --remote-debugging-port=9222 --user-data-dir=/tmp/nas-cdp --no-first-run --no-default-browser-check`
  - Verify: open `http://127.0.0.1:9222/json/version`

## Commit & Pull Request Guidelines

- Prefer Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`) with a short, specific subject.
- PRs should include: intent, a minimal NAS script reproducer, which docs/spec sections it touches, and commands run (at least `cargo test`).

## Architecture Notes (for contributors/agents)

- Stateless engine (see `docs/design_v1.4.md`): state is passed in/out; avoid hidden global state.
- Reserved namespace:
  - `__nas__` is reserved for `__nas__.schema.*` and `__nas__.settings.*`.
  - `__attr` is schema-only; reject data paths containing `.__attr` to keep state “pure JSON”.
- Parser constraints (spec v1.4):
  - `\\n` is a hard statement separator.
  - Do **not** add multi-line `{...}` / `[...]` / `@TABLE...` literals; use blocks (`path:` + indented assignments) for complex writes.
- Schema shape (v1.5 direction):
  - Canonical A: `__nas__.schema.users.age.__attr...`
  - Compatibility B: `__nas__.schema.users.__attr.fields.age.__attr...`
- Tables (v1.5 direction; LLM-friendly):
  - Prefer **array-of-objects** in state: `users = [{"id":1,"name":"Alice"}, ...]`.
  - Do **not** support legacy `{"__type":"table","fields","rows"}` as a table; it is treated as a normal object (no migration/projection).
  - Conditional paths support deep updates and multiple `[...]` segments (nested tables / object-in-cell paths).
  - Condition 0-match emits a trace warning and is treated as no-op (no validation errors).
  - Missing column on matched conditional assign dynamically creates the column; optional warning via `__nas__.settings.table.warn_dynamic_column = true`.
  - `@TABLE{...}` creation auto-writes `__nas__.schema.<path>.__attr.type = "table"` (and `__attr.fields_order` if absent) to keep table identity unambiguous.
  - Deep updates are **strict**: only create containers on `null/missing`; error if an intermediate is a non-container (e.g. `a.b = 2` then `a.b.c = ...`).
- Reporting knobs:
  - `__nas__.settings.report.format = "jsonc" | "toon" | "nas"` (NAS dump).
  - `__nas__.settings.report.annotate = true` injects schema descriptions (`__attr.description`) into TOON output.
  - `__nas__.settings.toon.force_tabular_arrays = true|false` (default `true`; when `false`, tabular arrays require uniform keys per TOON spec).
- Runner contract (JS-Slash-Runner/SillyTavern):
  - Events differ by role: user messages often emit `MESSAGE_SENT`, assistant messages `MESSAGE_RECEIVED`; handle both (plus swipe/edit).
  - NAS script extraction: execute all ```nas fences inside `<UpdateVariable>...</UpdateVariable>`; otherwise execute only the **last** ```nas fence.
  - Swipe/regeneration: rerun from the state **before** the assistant message.
- Spec workflow (important):
  - Track deltas/open questions in `docs/patch_v1.5.md` and current work in `docs/work_plan.md`.
  - If a serious spec ambiguity/divergence is found, ask early before locking in behavior (primary user is the LLM author/DM).
