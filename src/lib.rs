//! Kotlin code generator — a self-contained declaration model + renderer
//! (KotlinPoet-style "spec model with raw code bodies").
//!
//! Declarations (files, classes, functions, properties, parameters, types,
//! annotations) are typed model values; imports and formatting derive from
//! the model. Statement **bodies** stay raw Kotlin text structured through
//! the indentation-aware [`Code`] builder.
//!
//! This crate is deliberately dependency-free: it receives model values and
//! strings, and produces source text and file paths. Consumers build the
//! model; this crate renders it.

mod code;
mod expr;
mod file;
mod model;
mod render;
mod slot;
mod types;

#[cfg(test)]
mod tests;

pub use code::Code;
// Re-exported for #193 / #199, which are the first consumers; `ExprSlot` is
// already used by the model's mechanical bridges.
#[allow(unused_imports)]
pub use expr::{
    fill_hole, free_names, has_hole, substitute, ArenaId, Binder, BindingId, ExprArena, KtExpr,
    KtLambda, KtLiteral, KtName, KtPattern, KtStmt, NameHint, Spelling,
};
pub use file::{merge_files, write_files, WriteKotlinError};
pub use model::{
    ClassKind, KtBody, KtClass, KtCtorParam, KtDecl, KtEnumEntry, KtFile, KtFun, KtFunInterface,
    KtParam, KtProperty, Vis,
};
#[allow(unused_imports)]
pub use slot::{
    AccessorTree, AnnotationSlot, ExprSlot, KtAccessor, KtAnnotation, PropertyValue,
    StaticAnnotationText,
};
pub use types::{ImportSet, KtType};
