# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## Project Overview

This is a **NAS Engine** (Natural Action Syntax Engine) project - a Rust implementation of a domain-specific language for state management designed for Large Language Models. The project is based on the specification in `plan_iter13`, which defines NAS v1.3.

**Key Concept**: NAS provides intuitive state management syntax using familiar operators (`=`, `+=`, `-=`) to reduce errors in LLM-generated state updates. It supports nested objects, array indexing, schema validation, and JSON output with comments.

## Architecture

### Core Components
- **Parser**: Uses `chumsky` parsing library with nightly features for parsing NAS syntax
- **State Engine**: Manages hierarchical state with support for:
  - Dot notation and array indexing (both `[0]` and `.0` syntax)
  - Context blocks with indentation-based scoping
  - Schema validation using `__attr` metadata
  - Null filtering and const constraints
- **Output Generator**: Produces JSONC (JSON with Comments) output

### Current State
The project is in early development with:
- Basic Rust project structure using edition 2024
- Chumsky dependency for parsing capabilities
- Placeholder implementation in `src/lib.rs`
- Comprehensive specification document in `plan_iter13`

## Development Commands

### Build and Check
```bash
cargo check          # Quick compilation check
cargo build          # Build debug version
cargo build --release # Build optimized release version
```

### Testing
```bash
cargo test           # Run all tests
cargo test --bin     # Run binary tests
```

### Running
```bash
cargo run            # Run the main binary (if main.rs exists)
```

## Development Notes

### Key Implementation Areas (based on specification)
1. **Parser Implementation**: Need to implement parsing for:
   - Assignment operators (`=`, `+=`, `-=`)
   - Context blocks with YAML-style indentation
   - Array indexing with both `[0]` and `.0` syntax
   - Schema definitions using `__nas__.schema.*` paths

2. **State Management**: Core data structures for:
   - Hierarchical state storage
   - Schema validation with `__attr` metadata
   - Context stack for nested blocks
   - Null value handling and filtering

3. **Validation Engine**: Rules for:
   - Type checking (string, number, boolean, array, object, any)
   - Constraint validation (required, const)
   - Const deep-freeze behavior
   - Schema fallback mechanisms

### Dependencies
- `chumsky v0.11.1` with `nightly` features - parsing library

### Project Structure
- `src/lib.rs` - Main library entry point (currently placeholder)
- `plan_iter13` - Complete NAS v1.3 specification document
- Standard Rust project with Cargo configuration

## Next Development Steps

The specification is comprehensive and detailed. Implementation should focus on:
1. Building the core parser for NAS syntax
2. Implementing state management data structures
3. Adding validation engine according to schema rules
4. Creating JSONC output formatter with comment injection

The spec document provides extensive examples and implementation details for each component.