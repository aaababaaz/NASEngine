# Repository Guidelines

## Project Structure & Module Organization

- `src/`: core NAS engine (lexer/parser/AST, execution engine, schema + validation, error reporting, TOON/JSONC output).
  - Entry points: `src/lib.rs` (library), `src/main.rs` (demo CLI).
  - Engine internals: `src/engine/` (path ops, schema, table ops, state/trace).
- `tests/`: Rust integration tests (`tests/*.rs`). Add regressions here for spec/behavior changes.
- `docs/`: specs + working notes:
  - Base spec: `docs/spec_v1.4.md`
  - Table/NoSQL semantics: `docs/NAS_with_NoSQL.md`
  - TOON format: `docs/TOON.md`
  - Deltas + decisions: `docs/patch_v1.5.md`
  - Current TODOs/process: `docs/work_plan.md`
- `nas-wasm-bridge/`: wasm-bindgen bridge crate for running the engine in JS (generated output: `nas-wasm-bridge/pkg/`).
- `nas-runner/`: JS-Slash-Runner/SillyTavern-side runner (bundle + automation tests; generated output: `nas-runner/dist/`).

## Build, Test, and Development Commands

- Rust:
  - `cargo build` / `cargo build --release`: build debug/release.
  - `cargo run`: run the demo CLI (`src/main.rs`).
  - `cargo test`: run all unit + integration tests.
  - `cargo test --test <file_stem>`: run one integration target (e.g. `cargo test --test table_schema_tests`).
  - `cargo fmt`: format (rustfmt).
  - `cargo clippy --all-targets --all-features -- -D warnings`: lint.
- WASM (optional):
  - `cd nas-wasm-bridge && wasm-pack build --target web`: rebuild bindings (generates `pkg/`).
  - If building manually, keep `wasm-bindgen-cli` aligned with the crate version (see `docs/work_plan.md`).
- Runner/JS (optional):
  - `cd nas-runner && node build.js`: rebuild `dist/nas_runner.bundle.js`.
  - `cd nas-runner && npm run test:node`: Node mock of JS-Slash-Runner contracts (fast smoke tests).
  - `cd nas-runner && npm run test:browser`: headless Chromium iframe bootstrap (predefine.js path).
  - `cd nas-runner && npm run test:live`: attach to a real SillyTavern tab via CDP.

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

- `__nas__` is reserved: only `__nas__.schema.*` and `__nas__.settings.*`; reject data paths containing `.__attr` to keep state “pure JSON”.
- Engine is intentionally **stateless** (see `docs/design_v1.4.md`): state is passed in/out; avoid hidden global state.
- Parser note: `\\n` is a hard statement separator—no multi-line `{...}` / `[...]` literals; use blocks (`path:` + indented assignments) for complex writes.
- Tables:
  - State representation is JSON **array-of-objects** (NoSQL style), not `{"__type":"table","fields","rows"}`.
  - TOON output renders array-of-objects as tabular arrays (`key[N]{fields}: …`) when possible.
  - Legacy states may still contain `{"__type":"table","fields","rows"}`; these should be migrated for compatibility at execution boundaries.
- v1.5 ergonomics (keep aligned with LLM usage):
  - Table condition **0-match** emits a trace warning and is treated as no-op (no validation errors).
  - Conditional deep updates and multiple `[...]` segments are allowed (nested tables / object-in-cell paths).
  - Missing column on matched conditional assign dynamically creates the column; optional warning via `__nas__.settings.table.warn_dynamic_column = true`.
- Reporting:
  - `__nas__.settings.report.format = "jsonc" | "toon"`.
  - `__nas__.settings.report.annotate = true` injects schema descriptions (`__attr.description`) into TOON output for LLM readability.
- Runner contract (JS-Slash-Runner/SillyTavern):
  - Events differ by role: user messages often emit `MESSAGE_SENT`, assistant messages `MESSAGE_RECEIVED`; handle both.
  - NAS script extraction: prefer executing fenced blocks inside `<UpdateVariable>...</UpdateVariable>`; otherwise execute only the **last** ```nas fence (avoid “thinking/draft” fences).
  - Swipe/regeneration: rerun from the state **before** the assistant message; ensure `nas_engine.build_id` changes when bundles are rebuilt.
- Spec workflow:
  - Track behavior deltas and open questions in `docs/patch_v1.5.md`.
  - Track current work items in `docs/work_plan.md`.
  - If a serious spec ambiguity/divergence is found, ask the user early before “locking in” behavior.
