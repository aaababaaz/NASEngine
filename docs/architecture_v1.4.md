# NAS Engine v1.4: Stateless & Compiler-Grade Architecture

## 1. Overview
This document describes the architecture of NAS Engine v1.4, which introduces a **Stateless Execution Model** and **Unified Constraint Violation** error handling system. This refactoring aligns the engine with "First Principles" of rigorous engineering and makes it exceptionally friendly for LLM integration.

## 2. Core Concepts

### 2.1 Stateless Execution (Pure Function)
The engine has been transformed from a stateful object (`NasEngine { state }`) to a pure function:
```rust
fn execute(input: ExecutionInput) -> ExecutionOutput
```
- **Input**: Contains the script and the *initial state* (immutable snapshot).
- **Output**: Contains the *new state*, execution trace, diff, and potential errors.
- **Benefit**:
    - **Idempotency**: Running the same script on the same state always produces the same result.
    - **Traceability**: Every execution produces a discrete artifact (`ExecutionOutput`) representing the transformation.
    - **No Hidden Context**: The LLM doesn't need to track hidden engine state; everything is explicit in the input/output.

### 2.2 Schema as State
The distinction between "Schema" (metadata) and "Data" has been eliminated at the architectural level:
- **Unified Tree**: Schemas are stored in the `__nas__.schema` path within the state itself.
- **Self-Hosting**: Schema definitions are just standard NAS assignment operations (e.g., `user.id.__attr.type = "string"`).
- **Security**: The `__nas__` namespace is protected by a security guard in the executor, allowing modifications only via valid schema definition patterns.

### 2.3 Unified Error Model
All failures are modeled as **Constraint Violations**:
- **Structured**: Errors are not strings, but structured data (`NasError` containing `Vec<ConstraintViolation>`).
- **Evidence-Based**: Violations carry "Evidence" (Expected vs Found) using native types (`Value`, `Token`, `SchemaType`).
- **Context-Aware**: Includes source location, logical context (Parsing/Validation), and source snippets.

## 3. Compiler-Grade Reporting
The engine now produces comprehensive reports suitable for both humans and LLMs:
- **Trace**: A step-by-step log of successful state mutations (`old -> new`), enabling "Chain of Thought" verification.
- **Diagnostics**: Detailed error messages with source code pointing (via `ariadne`).
- **Annotated State**: The final state is dumped as JSONC, with schema descriptions injected as comments. This allows an LLM to see the *data*, *structure*, and *constraints* in a single view.

## 4. Implementation Details
- **Lexer**: Strict token validation with indentation handling.
- **Parser**: `chumsky`-based combinators producing an AST.
- **Engine**: Stateless interpreter with recursive schema validation and diff computation.
- **StateDiff**: Computes precise added/removed/modified sets for downstream analysis.