# Repository Guidelines

## Project Structure & Module Organization

- `src/`: core NAS engine (lexer/parser/AST, execution engine, schema + validation, reporting).
  - Entry points: `src/lib.rs` (library), `src/main.rs` (demo CLI).
  - Engine internals live under `src/engine/`.
- `tests/`: Rust integration tests (`tests/*.rs`) for parsing/execution/schema/reporting.
- `docs/`: specs + working notes (`docs/spec_v1.4.md`, `docs/NAS_with_NoSQL.md`, `docs/TOON.md`) and deltas/TODOs (`docs/patch_v1.5.md`, `docs/work_plan.md`).
- `nas-wasm-bridge/`: wasm-bindgen bridge (generated output: `nas-wasm-bridge/pkg/`).
- `nas-runner/`: JS-Slash-Runner-compatible bundle + test harness (generated output: `nas-runner/dist/`).

## Build, Test, and Development Commands

- `cargo build` / `cargo build --release`: build debug/release.
- `cargo run`: run the demo CLI.
- `cargo test` / `cargo test --test <file_stem>`: run all tests or a single integration target (e.g. `cargo test --test table_schema_tests`).
- `cargo fmt`: format (rustfmt); `cargo clippy --all-targets --all-features -- -D warnings`: lint.
- Runner/JS: `cd nas-runner && node build.js`, then `npm run test:node` / `test:browser` / `test:live`.

## Coding Style & Naming

- Rust 2021; prefer small modules, explicit error types, minimal diffs.
- Naming: files/modules `snake_case`, types `CamelCase`, functions `snake_case`.
- Don’t edit generated outputs: `target/`, `nas-wasm-bridge/pkg/`, `nas-runner/dist/`.

## Testing Guidelines

- Add regression tests under `tests/` whenever fixing engine behavior; assert both final state (`State::to_json()`) and trace/error/report output.
- Runner tests: `npm run test:node` (fast), `npm run test:browser` (iframe bootstrap), `npm run test:live` (real tab via CDP).
- CDP example: `chromium --remote-debugging-port=9222 --user-data-dir=/tmp/nas-cdp`.

## Commit & Pull Request Guidelines

- Prefer Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`) with a short, specific subject.
- PRs should include: intent, a minimal NAS script reproducer, which docs/spec sections it touches, and commands run (at least `cargo test`).

## Architecture Notes (for contributors/agents)

- `__nas__` is reserved: only `__nas__.schema.*` and `__nas__.settings.*`; reject data paths containing `.__attr` to keep state “pure JSON”.
- Table data in state is **array-of-objects** (NoSQL style); TOON renders arrays-of-objects as tabular arrays (`key[N]{fields}: …`). Legacy `{"__type":"table","fields","rows"}` may appear in old states and is migrated for compatibility.
- Engine is intentionally **stateless** (see `docs/design_v1.4.md`): state is passed in/out; avoid hidden global state.
- Parser note: `\\n` is a hard statement separator—no multi-line `{...}` / `[...]` literals; use blocks (`path:` + indented assignments) for complex writes.
- Keep behavior changes tracked in `docs/patch_v1.5.md`; keep current work/TODOs in `docs/work_plan.md`.
