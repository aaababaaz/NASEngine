# NAS Engine Work Plan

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

## Phase 4: Optimization & Refinement [PENDING]
- [ ] Optimization for large table queries (indexing).
- [ ] Refinement of error messages.
- [ ] Clean up of legacy tests and warnings.
