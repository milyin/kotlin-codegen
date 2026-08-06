# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

The next release is **breaking**, so it needs a `0.2.0` version bump: under
SemVer a `0.x` crate signals incompatibility by raising the minor. Several
changes since `0.1.0` alter the public model, this one included.

### Added

- Generation-time validation: `KtFile::validate` / `validate_with`,
  `Diagnostic`, `Check`, `Severity` and `ValidationPolicy`, run by
  `merge_files` and `write_files`. `merge_files_with` / `write_files_with`
  expose per-check severities and return surviving warnings.
- Kotlin identifier utilities: `is_valid_kotlin_ident`, `mangle_kotlin_ident`,
  `escape_kotlin_ident`, `is_escaped_kotlin_ident`, `is_writable_kotlin_ident`,
  `is_kotlin_hard_keyword`, `KOTLIN_HARD_KEYWORDS`, plus the package-path
  equivalents.
- Extension functions: `receiver` on `KtFun` and `KtFunSig`, with
  `KtType::render_receiver` for the parentheses a function-type receiver needs.
- `open` and `sealed` classes, named companion objects, and `KtFunSig` for
  abstract members.
- `KOTLIN_BANNER` and `merged_file_path` are exported; both were previously
  `pub` inside private modules and unreachable.
- Two runnable examples, `showcase` and `invalid`, pinned by golden files.

### Changed — breaking

- `KtClassKind` variants carry their own data, so constructor parameters,
  enum entries and the class modifier live on the kind rather than on
  `KtClass`. `Plain`/`Abstract` became `Class { modifier }`, and `Companion`
  and `ValueInline` are gone.
- A companion object is `KtCompanion`, reached only through
  `KtClass::companion`; `KtClass::companion_object()` is removed.
- Supertypes are `KtSupertypes { superclass, interfaces }`;
  `KtClass::supertype()` is replaced by `extends` and `implements`.
- `KtFunInterface::method` is a `KtFunSig`, which cannot carry a body.
- `external` is a `KtBody` variant set by `KtFun::external()`, not a modifier
  string.
- `KtFun` and `KtFunSig` gained a `receiver` field. Callers using the builders
  are unaffected; a caller constructing either with a **struct literal** must
  add it.

## 0.1.0

Initial release.

- Declaration model for Kotlin sources: files, classes, enums, functions,
  functional interfaces, properties, parameters, and constructor parameters.
- Indentation-aware `KtCode` builder for rendering statement and expression
  bodies.
- Renderer that turns the model into formatted Kotlin source, with a
  configurable file banner.
- File writer (`write_files`) with ownership-marker safety and `merge_files`
  helper that validates function-overload uniqueness.
- Import collection and `KtType` modelling with no external dependencies.
