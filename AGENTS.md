# Repository Guidelines

## Project Structure & Module Organization

- `src/`: core NAS engine (lexer/parser/AST, execution engine, error reporting). `src/lib.rs` is the library entry; `src/main.rs` is a small demo CLI.
- `tests/`: Rust integration tests (`tests/*.rs`) covering parsing, execution, schema rules, and report formatting.
- `docs/`: design/spec references (see `docs/spec_v1.4.md` and `docs/architecture_v1.4.md`).
- `nas-wasm-bridge/`: WebAssembly bindings (crate compiled via `wasm-bindgen`) for running the engine in JS.
- `nas-runner/`: standalone JS bundling utilities (produces browser-friendly bundles in `nas-runner/dist/`).
- `plan_iter13`, `plan_iter14`: historical spec snapshots.

## Build, Test, and Development Commands

- `cargo build` / `cargo build --release`: build debug/optimized binaries and library.
- `cargo run`: run the demo CLI in `src/main.rs`.
- `cargo test`: run all unit + integration tests.
- `cargo test --test parser_tests`: run a single integration test target (maps to `tests/parser_tests.rs`).
- `cargo fmt`: format Rust code (rustfmt defaults).
- `cargo clippy --all-targets --all-features -- -D warnings`: lint (recommended before PRs).

WASM (optional):
- `cd nas-wasm-bridge && wasm-pack build --target web`: regenerate `nas-wasm-bridge/pkg/`.
- `node nas-runner/build.js`: bundle the wasm output into `nas-runner/dist/`.

## Coding Style & Naming Conventions

- Rust edition: 2021 (see `Cargo.toml`). Prefer idiomatic Rust, small modules, and explicit error types.
- Naming: files/modules `snake_case.rs`, types `CamelCase`, functions `snake_case`.
- Avoid editing generated artifacts (see below); keep public APIs documented and stable.

## Testing Guidelines

- Add regression tests under `tests/` when fixing bugs (name files by area, e.g. `parser_*`, `engine_*`, `reporting_*`).
- Tests should assert both state results and error/report output when relevant.

## Commit & Pull Request Guidelines

- Commit history is mixed (some `feat:`/`fix:` Conventional Commits, some `check*`/`checkpoint*`). For new work, prefer Conventional Commits with a short subject (English or Chinese is fine), e.g. `fix: handle 0-match table updates`.
- PRs: describe intent, include a minimal NAS script example, link any relevant spec/doc (`docs/`), and note the commands you ran (at least `cargo test`).

## Generated Files & Artifacts

- Do not hand-edit `target/`, `nas-runner/dist/`, or `nas-wasm-bridge/pkg/` outputs; regenerate them via the commands above.
