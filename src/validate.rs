//! Checking a [`KtFile`] before it is written.
//!
//! A *program* builds the declaration model, so the mistakes are program
//! mistakes: a name derived from a Rust field that happens to be `object`, two
//! generated classes that mangle to the same name. Without a check here those
//! surface much later, when the Kotlin compiler runs — often in a different
//! build, against a generated file that gives no hint about what produced it.
//!
//! Two rules bound what belongs here:
//!
//! 1. **Only what the model proves.** No type resolution, no parsing of the raw
//!    text inside [`KtCode`](super::KtCode) bodies. Whether `io.zenoh.ZSession`
//!    exists is the compiler's question, not ours.
//! 2. **No false positives.** A check that occasionally fires on correct output
//!    is worse than no check, because the first false alarm teaches people to
//!    switch the checks off.
//!
//! Validation is a **separate read-only pass**: the model stays a plain data
//! structure, the builders stay infallible, and
//! [`render`](super::KtFile::render) stays infallible too — rendering a model
//! you already know is broken is exactly what you want while debugging a
//! generator. The checks run on the *write* path instead
//! ([`merge_files`](super::merge_files), [`write_files`](super::write_files)).

use std::collections::BTreeMap;

use super::{
    ident::{is_valid_kotlin_package, is_writable_kotlin_ident},
    model::{KtClass, KtDecl, KtFile},
};

/// Which check produced a [`Diagnostic`].
///
/// Consumers match on this to override a severity, so it is the stable name of
/// a check rather than its message.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Check {
    /// A declared name is not something Kotlin can write.
    InvalidIdentifier,
    /// A file's package is not a legal Kotlin package path.
    InvalidPackage,
    /// Two top-level declarations in one package share a name.
    DuplicateDeclaration,
    /// Two distinct FQNs referenced from raw text share a simple name, so the
    /// text cannot be made to refer to both.
    ImportCollision,
}

impl Check {
    /// The stable, greppable name of this check.
    pub fn name(self) -> &'static str {
        match self {
            Check::InvalidIdentifier => "invalid-identifier",
            Check::InvalidPackage => "invalid-package",
            Check::DuplicateDeclaration => "duplicate-declaration",
            Check::ImportCollision => "import-collision",
        }
    }
}

impl std::fmt::Display for Check {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// How much a diagnostic matters. A [`Check`] set to neither is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// Reported, but does not stop generation.
    Warning,
    /// Stops generation.
    Error,
}

impl std::fmt::Display for Severity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Severity::Warning => "warning",
            Severity::Error => "error",
        })
    }
}

/// One problem found in a [`KtFile`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub check: Check,
    pub severity: Severity,
    /// Where the problem is, as a path through the declaration tree —
    /// `io.zenoh.jni.session/ZSession/Companion`. The model has no source
    /// positions, so this is how a diagnostic is located.
    pub scope: String,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} [{}] in `{}`: {}",
            self.severity, self.check, self.scope, self.message
        )
    }
}

/// Per-check severity, so a consumer can downgrade or disable a check instead
/// of pinning an old version of this crate when one misfires.
///
/// Every check is an error by default.
///
/// ```
/// use kotlin_codegen::{Check, Severity, ValidationPolicy};
/// let policy = ValidationPolicy::new().warn(Check::DuplicateDeclaration);
/// assert_eq!(
///     policy.severity_of(Check::DuplicateDeclaration),
///     Some(Severity::Warning)
/// );
/// ```
#[derive(Clone, Debug, Default)]
pub struct ValidationPolicy {
    /// Only the overrides; anything absent is [`Severity::Error`].
    overrides: BTreeMap<Check, Option<Severity>>,
}

impl ValidationPolicy {
    /// Every check an error.
    pub fn new() -> Self {
        Self::default()
    }

    /// Report `check` but keep generating.
    pub fn warn(mut self, check: Check) -> Self {
        self.overrides.insert(check, Some(Severity::Warning));
        self
    }

    /// Stop generating on `check` (the default).
    pub fn deny(mut self, check: Check) -> Self {
        self.overrides.insert(check, Some(Severity::Error));
        self
    }

    /// Turn `check` off entirely.
    pub fn allow(mut self, check: Check) -> Self {
        self.overrides.insert(check, None);
        self
    }

    /// The effective severity of `check`, or `None` when it is off.
    pub fn severity_of(&self, check: Check) -> Option<Severity> {
        self.overrides
            .get(&check)
            .copied()
            .unwrap_or(Some(Severity::Error))
    }
}

/// Collects diagnostics under the active policy, dropping the ones that are
/// switched off so no check pays for a report nobody wants.
pub(crate) struct Diagnostics<'a> {
    policy: &'a ValidationPolicy,
    out: Vec<Diagnostic>,
}

impl<'a> Diagnostics<'a> {
    pub(crate) fn new(policy: &'a ValidationPolicy) -> Self {
        Self {
            policy,
            out: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, check: Check, scope: &str, message: String) {
        if let Some(severity) = self.policy.severity_of(check) {
            self.out.push(Diagnostic {
                check,
                severity,
                scope: scope.to_string(),
                message,
            });
        }
    }

    pub(crate) fn finish(self) -> Vec<Diagnostic> {
        self.out
    }
}

impl KtFile {
    /// Every problem in this file, with each check at its default severity
    /// (error). An empty result means the file is as good as the model can
    /// prove — see the [module docs](self) for what that does and does not
    /// cover.
    pub fn validate(&self) -> Vec<Diagnostic> {
        self.validate_with(&ValidationPolicy::new())
    }

    /// [`KtFile::validate`] with per-check severities.
    pub fn validate_with(&self, policy: &ValidationPolicy) -> Vec<Diagnostic> {
        let mut d = Diagnostics::new(policy);
        check_identifiers(self, &mut d);
        check_top_level_names(self, &mut d);
        check_extra_imports(self, &mut d);
        d.finish()
    }
}

/// Two top-level declarations in one package sharing a name.
///
/// Functions are exempt because same-named functions may be overloads, and
/// `Raw` blocks are opaque. Both of those are revisited when the check learns
/// about scopes and namespaces; this is the rule as it has always stood.
fn check_top_level_names(file: &KtFile, d: &mut Diagnostics<'_>) {
    let mut seen: BTreeMap<&str, ()> = BTreeMap::new();
    for decl in &file.decls {
        let unique_required = matches!(
            decl,
            KtDecl::Class(_) | KtDecl::TypeAlias { .. } | KtDecl::Property(_)
        );
        if !unique_required || decl.name().is_empty() {
            continue;
        }
        if seen.insert(decl.name(), ()).is_some() {
            d.push(
                Check::DuplicateDeclaration,
                &file.package,
                format!("duplicate declaration `{}`", decl.name()),
            );
        }
    }
}

/// Extra imports carry pre-shortened raw-text references, so a simple-name
/// collision between two distinct FQNs cannot be repaired by qualifying a use
/// site the way a modelled type's can — the raw text already says `Foo`.
///
/// Lowercase simple names are exempt: those are top-level *function* imports,
/// which Kotlin allows to overload across packages.
fn check_extra_imports(file: &KtFile, d: &mut Diagnostics<'_>) {
    let mut by_simple: BTreeMap<&str, &str> = BTreeMap::new();
    for imp in &file.extra_imports {
        let simple = imp.rsplit_once('.').map(|(_, s)| s).unwrap_or(imp.as_str());
        if simple.chars().next().is_some_and(|c| c.is_lowercase()) {
            continue;
        }
        if let Some(prev) = by_simple.insert(simple, imp.as_str()) {
            if prev != imp.as_str() {
                d.push(
                    Check::ImportCollision,
                    &file.package,
                    format!("import simple-name collision: `{prev}` and `{imp}`"),
                );
            }
        }
    }
}

/// Every name the model will write out is a legal Kotlin identifier.
///
/// Deliberately *not* checked, because they are free-form fragments rather than
/// plain identifiers and checking them would produce false positives: generic
/// parameter lists (`out R`, `T : Comparable<T>`), annotations, modifier
/// keywords, and a `Raw` block's name — that last one is a merge identity, not
/// something rendered.
fn check_identifiers(file: &KtFile, d: &mut Diagnostics<'_>) {
    if !is_valid_kotlin_package(&file.package) {
        d.push(
            Check::InvalidPackage,
            &file.package,
            format!("`{}` is not a valid Kotlin package path", file.package),
        );
    }
    for decl in &file.decls {
        check_decl_identifiers(decl, &file.package, d);
    }
}

fn check_ident(name: &str, what: &str, scope: &str, d: &mut Diagnostics<'_>) {
    if !is_writable_kotlin_ident(name) {
        d.push(
            Check::InvalidIdentifier,
            scope,
            format!("{what} name `{name}` is not a valid Kotlin identifier"),
        );
    }
}

fn check_decl_identifiers(decl: &KtDecl, scope: &str, d: &mut Diagnostics<'_>) {
    match decl {
        KtDecl::Class(c) => check_class_identifiers(c, scope, d),
        KtDecl::Fun(f) => {
            check_ident(&f.name, "function", scope, d);
            let inner = format!("{scope}/{}", f.name);
            for p in &f.params {
                check_ident(&p.name, "parameter", &inner, d);
            }
        }
        KtDecl::FunInterface(i) => {
            check_ident(&i.name, "fun interface", scope, d);
            let inner = format!("{scope}/{}", i.name);
            check_ident(&i.method.name, "function", &inner, d);
            let method = format!("{inner}/{}", i.method.name);
            for p in &i.method.params {
                check_ident(&p.name, "parameter", &method, d);
            }
        }
        KtDecl::Property(p) => check_ident(&p.name, "property", scope, d),
        KtDecl::TypeAlias { name, .. } => check_ident(name, "type alias", scope, d),
        // A `Raw` block's name is its merge identity, never rendered.
        KtDecl::Raw { .. } => {}
    }
}

fn check_class_identifiers(c: &KtClass, scope: &str, d: &mut Diagnostics<'_>) {
    check_ident(&c.name, "class", scope, d);
    let inner = format!("{scope}/{}", c.name);
    for p in c.ctor_params() {
        check_ident(&p.name, "constructor parameter", &inner, d);
    }
    for e in c.kind.entries() {
        check_ident(&e.name, "enum entry", &inner, d);
    }
    for m in &c.members {
        check_decl_identifiers(m, &inner, d);
    }
    if let Some(comp) = &c.companion {
        if let Some(name) = &comp.name {
            check_ident(name, "companion object", &inner, d);
        }
        let cscope = format!("{inner}/{}", comp.name.as_deref().unwrap_or("Companion"));
        for m in &comp.members {
            check_decl_identifiers(m, &cscope, d);
        }
    }
}
