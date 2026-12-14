---
trigger: always_on
---
# Architecture Rules for pipesql-rs

- Build a real lexer, recursive-descent parser, typed AST, and structured SQL lowering pass. Never use regex or ad-hoc string replacement to translate pipe syntax.
- Preserve byte and line/column spans on every token and AST node. Surface parse and semantic errors via `miette` diagnostics.
- Keep `pipesql-core` completely free of DataFusion, Tokio, and Python dependencies so downstream crates (including `lakewatch-local`) can embed the compiler with minimal compile time.
- Avoid `unwrap()` and `expect()` in library code outside tests. Return typed `Result` errors via `thiserror`.
- Keep all tests 100% offline with zero network calls.
