# AGENTS.md - sysguard Development Guide

## Project Overview

This is a Rust project (`sysguard`) using Rust edition 2024. The project is in early stages with minimal dependencies.

## Build, Lint, and Test Commands

### Build
```bash
cargo build
cargo build --release
```

### Run
```bash
cargo run
cargo run --release
```

### Lint & Format
```bash
cargo fmt                    # Format code
cargo fmt -- --check         # Check formatting without changes
cargo clippy                  # Run clippy lints
cargo clippy -- -W clippy::all  # Warn on all clippy lints
```

### Test
```bash
cargo test                    # Run all tests
cargo test --release          # Run tests in release mode
cargo test <test_name>        # Run specific test (partial name match)
cargo test -- --nocapture     # Show print statements in tests
cargo test -- --test-threads=1  # Run tests single-threaded
```

## Code Style Guidelines

### Naming Conventions
- Functions/variables: `snake_case`
- Types/Traits: `CamelCase`
- Constants: `SCREAMING_SNAKE_CASE`
- No `get_` prefix: use `name()` not `get_name()`
- Iterator methods: `iter()` / `iter_mut()` / `into_iter()`
- Conversion: `as_` (cheap ref), `to_` (expensive), `into_` (ownership)

### Formatting
- Use `cargo fmt` / rustfmt for all formatting
- Use 4 spaces for indentation
- Maximum line length: 100 characters (default)

### Imports
- Group imports: std → external → local
- Use `use` statements fully (no `::thing`)
- Prefer absolute paths from crate root

### Error Handling
- Use `?` for error propagation (not `try!()` macro)
- Use `expect()` when value is guaranteed
- Use `panic!` only for unrecoverable/bug states
- **Library code**: Use `thiserror` for typed errors
- **Application code**: Use `anyhow` for ergonomic errors
- Use `Option<T>` when absence is normal (e.g., `find()`, `get()`)

### Memory & Lifetimes
- Use meaningful lifetime names: `'src`, `'ctx` not just `'a`
- Prefer `try_borrow()` for RefCell to avoid panic
- Use `Vec::with_capacity()`, `String::with_capacity()` for pre-allocation

### Concurrency
- Identify lock ordering to prevent deadlocks
- Use atomics for primitives (not Mutex for bool/usize)
- Don't hold locks across `await` points

### Unsafe Rust
- Avoid unless necessary (FFI, performance-critical code)
- Always include `SAFETY` comments explaining invariants
- Prefer safe abstractions over raw unsafe code
- Use `#[repr(C)]` and `#[repr(transparent)]` intentionally

### Documentation
- Use `///` for public items
- Use `//!` for module-level documentation
- Document unsafe code with safety requirements

## Project-Specific Rules

### Module Implementation
1. **Before implementing a new module, search online for existing libraries** that may provide the needed functionality
2. **Unit tests must be placed in the `tests/` folder** - do NOT write tests directly in source files
3. **Leverage skills from `.opencode/skills/`** - use them as the primary thinking framework for problem-solving

### Skills Available
Key skills to use:
- `rust-router` - for all Rust questions (HIGHEST PRIORITY)
- `m06-error-handling` - for error handling patterns
- `m01-ownership` / `m02-resource` / `m03-mutability` - for ownership and borrowing issues
- `m04-zero-cost` - for generics and traits
- `coding-guidelines` - for code style and formatting
- `unsafe-checker` - when working with unsafe code
- `domain-cli` - for CLI tool development

## Deprecated Patterns (Use Instead)

| Deprecated | Use Instead |
|------------|-------------|
| `lazy_static!` | `std::sync::OnceLock` (1.70+) |
| `once_cell::Lazy` | `std::sync::LazyLock` (1.80+) |
| `std::sync::mpsc` | `crossbeam::channel` |
| `failure`/`error-chain` | `thiserror`/`anyhow` |
| `try!()` macro | `?` operator |

## Lint Configuration

Add to your code:
```rust
#![warn(clippy::all)]
#![deny(clippy::perf)]
```

## Quick Reference

```
Naming: snake_case (fn/var), CamelCase (type), SCREAMING_CASE (const)
Format: rustfmt (just use it)
Docs: /// for public items, //! for module docs
Tests: tests/ directory only
Errors: ? propagation, thiserror (lib), anyhow (app)
```
