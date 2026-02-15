# Repository Guidelines

## Project Structure

- `src/`: core engine (lexer/parser/AST, execution + schema validation, reporting/TOON). Entrypoints: `src/lib.rs` (library), `src/main.rs` (demo CLI).
- `tests/`: Rust integration tests (`tests/*.rs`)—add regressions here.
- `docs/`: specs + patch notes (`spec_v1.4.md`, `NAS_with_NoSQL.md`, `TOON.md`, `patch_v1.5.md`, `work_plan.md`).
- `nas-wasm-bridge/`: wasm-bindgen bridge (generated `nas-wasm-bridge/pkg/`).
- `nas-runner/`: JS-Slash-Runner bundle + harness (generated `nas-runner/dist/`).

## Build, Test, and Dev Commands

- `cargo build` / `cargo build --release`: build.
- `cargo test` / `cargo test --test <name>`: run all tests or one integration test.
- `cargo fmt`: format; `cargo clippy --all-targets --all-features -- -D warnings`: lint.
- Runner: `cd nas-runner && node build.js`, `npm run test:node`, `npm run test:browser`, `npm run test:live` (CDP attach to a real tab).

## Coding Style & Naming

- Rust 2021; prefer small modules, explicit error types, minimal diffs.
- Naming: files/modules `snake_case`, types `CamelCase`, functions `snake_case`.
- Don’t edit generated outputs: `target/`, `nas-wasm-bridge/pkg/`, `nas-runner/dist/`.

## Data Model & Settings

- `__nas__` is reserved: only `__nas__.schema.*` and `__nas__.settings.*`; reject data paths containing `.__attr`.
- Tables in state use JSON **array-of-objects**; TOON renders these as tabular arrays (`key[N]{fields}: …`). Legacy `{"__type":"table","fields","rows"}` may appear in old states and is migrated for compatibility.
- Useful settings: `__nas__.settings.transaction_atomic_mode`, `__nas__.settings.table.warn_dynamic_column`, `__nas__.settings.report.{format,compact,annotate}`.

## Testing & PRs

- Assert both state (`State::to_json()`) and trace/error/report output.
- Prefer Conventional Commits (`feat:`, `fix:`, `refactor:`, `docs:`, `test:`). PRs: include a minimal NAS script repro, relevant doc links, and commands run.
