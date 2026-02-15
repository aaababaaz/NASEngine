# Repository Guidelines

## Project Structure & Module Organization

- `src/`: Rust library + demo CLI.
  - Core language: `src/lexer.rs`, `src/parser.rs`, `src/ast.rs`, `src/token.rs`, `src/value.rs`.
  - Execution engine: `src/engine/` (entry `src/engine/mod.rs`).
  - Reporting/output: `src/reporting.rs`, `src/toon.rs`.
  - Entrypoints: `src/lib.rs` (library), `src/main.rs` (demo CLI).
- `tests/`: Rust integration tests (`tests/*.rs`) for lexer/parser/engine/schema/reporting (prefer adding regression tests here).
- `docs/`: specs and working notes:
  - `docs/spec_v1.4.md` (base spec), `docs/NAS_with_NoSQL.md` (table/conditions), `docs/TOON.md` (TOON format)
  - `docs/patch_v1.5.md` (v1.5 deltas), `docs/work_plan.md` (current TODOs)
- `nas-wasm-bridge/`: wasm-bindgen bridge for running the engine in JS.
- `nas-runner/`: JS bundling utilities (outputs to `nas-runner/dist/`).

## Build, Test, and Development Commands

- `cargo build` / `cargo build --release`: build library + binary.
- `cargo run`: run the demo CLI (`src/main.rs`).
- `cargo test`: run all tests.
- `cargo test --test table_dynamic_nested_tests`: run a single integration test file.
- `cargo fmt`: format (rustfmt).
- `cargo clippy --all-targets --all-features -- -D warnings`: lint (recommended before PRs).

WASM/Runner (optional):
- `cd nas-wasm-bridge && wasm-pack build --target web`: rebuild wasm bindings.
- `cd nas-runner && node build.js`: rebuild `dist/nas_runner.bundle.js`.
- `cd nas-runner && npm run test:node` / `npm run test:browser`: runner integration tests (Node mock / headless Chromium iframe).

## Coding Style & Naming Conventions

- Rust edition: 2021. Prefer small modules, explicit error types, and minimal surface-area changes.
- Naming: `snake_case.rs`, `snake_case()` functions, `CamelCase` types.
- Avoid editing generated artifacts; keep public APIs stable (`execute`, `ExecutionOutput`, report formats).

## Testing Guidelines

- Add regression tests under `tests/` when fixing bugs (name by area, e.g. `table_*`, `parser_*`, `report_*`).
- Assert both final state (`State::to_json()`) and trace/error behavior when relevant (especially schema/validation).

## Commit & Pull Request Guidelines

- Commit history is mixed; for new work prefer Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`).
- PRs should include: intent, a minimal NAS script reproducer, which docs/spec sections it touches, and commands run (`cargo test`, optionally `cargo clippy`).

## Security & Configuration Tips

- `__nas__` is reserved: execution should only allow `__nas__.schema.*` and `__nas__.settings.*`.
- `__attr` is schema-only; data paths containing `.__attr` must be rejected to keep state “pure”.
- Useful knobs: `__nas__.settings.transaction_atomic_mode`, `__nas__.settings.report.format`, `__nas__.settings.table.warn_dynamic_column`.

## Generated Files & Artifacts

- Do not hand-edit `target/`, `nas-runner/dist/`, or `nas-wasm-bridge/pkg/`; regenerate via the commands above.
