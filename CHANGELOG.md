# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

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
