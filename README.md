# kotlin-codegen

A declaration model and renderer for generating Kotlin source code — a
KotlinPoet-style "spec model with raw code bodies", implemented in Rust with
zero dependencies.

Declarations (files, classes, functions, properties, parameters, types,
annotations) are typed model values (`KtFile`, `KtClass`, `KtFun`, `KtType`,
…); imports and formatting derive from the model automatically via
`ImportSet`. Statement **bodies** stay raw Kotlin text, structured through the
indentation-aware `Code` builder rather than modeled as a full expression AST.

You build a `KtFile` out of typed pieces, and the renderer produces
formatted, import-complete Kotlin source text plus a file-writer that lays
the result out on disk.

## Why

If you're generating Kotlin source from another language (a code generator,
a build script, an FFI binding tool, anything that needs to emit `.kt`
files), you want to build up classes and functions as structured data rather
than concatenating strings by hand — imports, indentation, and naming get
error-prone fast when done manually. `kotlin-codegen` gives you that
structure for declarations while staying out of the way for the actual
statement bodies, which are just Kotlin text you write directly.

## Status

Early, dependency-free, and intentionally minimal. No macros, no derive, no
external crates — just a plain declaration model and a renderer.

## License

Licensed under either of

- Apache License, Version 2.0
- MIT license

at your option.
