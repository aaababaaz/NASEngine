// settings.template.nas
//
// Purpose
// - This is a copy/paste template that documents **all currently supported** `__nas__.settings.*` keys.
// - Put the part you need at the top of your NAS script, or inside a `[NAS_InitVar]` lorebook entry (runner-side).
//
// Notes
// - `__nas__` is reserved for engine internals (`schema` + `settings`). It is typically hidden from formatted state output.
// - Unknown/unsupported settings are ignored (safe to keep placeholders, but they will have no effect).
// - `transaction_atomic_mode` is read from the **input state at run start**. Setting it inside the same script affects
//   subsequent runs (when state is persisted by the host), not the current run.
//
// ---------------------------------------------------------------------------
// 1) Execution Mode
// ---------------------------------------------------------------------------
__nas__.settings:
  // `transaction_atomic_mode` (bool, default: true)
  //
  // - true (atomic): stop executing further statements after the first parse/runtime error.
  //   You still get a trace + structured error report, and `final_state` may include partial progress up to the error.
  //
  // - false (non-atomic): continue executing later statements even after errors, collecting all violations in trace.
  //   This is recommended for DM/LLM “narration + bookkeeping in parallel”, where you prefer “best-effort writes”.
  transaction_atomic_mode = true

  // -------------------------------------------------------------------------
  // 2) Table / NoSQL Ergonomics
  // -------------------------------------------------------------------------
  table:
    // `warn_dynamic_column` (bool, default: false)
    //
    // When a conditional update matches rows and writes a field that does not exist in some/all matched rows, v1.5
    // creates the column dynamically (NoSQL style). Enabling this emits a trace Warning like:
    //   "Dynamic column created: senior"
    //
    // Use this to reduce “typo silently becomes a new column” risk in long-running narratives.
    warn_dynamic_column = false

    // (Reserved / not implemented yet)
    // `missing_column` ("add" | "error")
    // - Idea: control behavior when a matched conditional update targets a missing column.
    // - Current behavior (v1.5): always "add" (dynamic column), optionally with `warn_dynamic_column`.
    // missing_column = "add"

  // -------------------------------------------------------------------------
  // 3) Reporting / Formatting
  // -------------------------------------------------------------------------
  report:
    // `format` ("jsonc" | "toon" | "nas", default: "jsonc")
    //
    // - "jsonc": JSON-with-comments style state output (comments come from schema `__attr.*`).
    // - "toon": TOON format output (see `docs/TOON.md`).
    // - "nas": executable NAS dump (state serialized as NAS blocks + assignments).
    //
    // This controls the formatted state output returned by the engine/wasm runner (and used in prompt templates).
    format = "jsonc"

    // `compact` (bool, default: false)
    //
    // Controls Ariadne’s error rendering style:
    // - false: more spacing (easier to read).
    // - true: more compact (less vertical space).
    compact = false

    // `annotate` (bool, default: false)
    //
    // When `format = "toon"` or `format = "nas"`:
    // - true: inject schema comments (`__attr.description`, plus `type/constraint`) into output.
    // - false: no schema annotations.
    //
    // Note: JSONC output already shows schema comments where available.
    annotate = false

  // -------------------------------------------------------------------------
  // 4) TOON-specific Settings
  // -------------------------------------------------------------------------
  toon:
    // `force_tabular_arrays` (bool, default: true)
    //
    // Applies when output is TOON, and schema declares `__attr.type = "table"` for the array path.
    //
    // - true: render array-of-objects as TOON “tabular arrays” even when rows are sparse/non-uniform.
    //         Missing cells are rendered as `null` to keep columns aligned.
    //
    // - false: follow TOON spec’s strict tabular detection (rows must share the same key set);
    //          otherwise fall back to “Objects as List Items”.
    force_tabular_arrays = true

// ---------------------------------------------------------------------------
// Common presets (copy only what you need)
// ---------------------------------------------------------------------------
//
// [Preset] DM / incremental bookkeeping (best-effort writes + annotated TOON)
// __nas__.settings.transaction_atomic_mode = false
// __nas__.settings.table.warn_dynamic_column = true
// __nas__.settings.report.format = "toon"
// __nas__.settings.report.annotate = true
//
// [Preset] Strict / CI-like (fail fast + stable JSONC)
// __nas__.settings.transaction_atomic_mode = true
// __nas__.settings.report.format = "jsonc"
// __nas__.settings.report.compact = true
