//! Declaration model: [`KtFile`] → [`KtDecl`] (classes, functions,
//! properties, type aliases, raw blocks). Chained builders throughout.
//! Rendering lives in [`super::render`]; this module is pure data.

use super::{code::KtCode, slot::KtPropertyValue, types::KtType};

/// Visibility modifier. `Public` renders explicitly (matching the existing
/// generated style); `Default` renders nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum KtVis {
    #[default]
    Default,
    Public,
    Internal,
    Private,
}

impl KtVis {
    pub(crate) fn prefix(self) -> &'static str {
        match self {
            KtVis::Default => "",
            KtVis::Public => "public ",
            KtVis::Internal => "internal ",
            KtVis::Private => "private ",
        }
    }
}

/// One Kotlin source file fragment: a package plus top-level declarations.
/// Fragments of the same package are merged by [`super::file::merge_files`].
#[derive(Clone, Debug)]
pub struct KtFile {
    pub package: String,
    pub decls: Vec<KtDecl>,
    /// FQNs referenced only inside raw text the model can't see (e.g. body
    /// strings built with pre-shortened type names). Registered into the
    /// file's import set before any declaration renders.
    pub extra_imports: Vec<String>,
    /// Override the banner line prepended to the rendered file.
    /// `None` uses the default banner constant from the renderer. `Some("")` suppresses it.
    pub banner: Option<String>,
}

impl KtFile {
    pub fn new(package: impl Into<String>) -> Self {
        Self {
            package: package.into(),
            decls: Vec::new(),
            extra_imports: Vec::new(),
            banner: None,
        }
    }

    /// Override the banner comment prepended to the rendered file.
    /// Pass `""` to suppress the banner entirely.
    pub fn banner(mut self, text: impl Into<String>) -> Self {
        self.banner = Some(text.into());
        self
    }

    pub fn decl(mut self, d: impl Into<KtDecl>) -> Self {
        self.decls.push(d.into());
        self
    }

    /// Register an FQN referenced only inside raw text.
    pub fn import(mut self, fqn: impl Into<String>) -> Self {
        self.extra_imports.push(fqn.into());
        self
    }

    pub fn imports(mut self, fqns: impl IntoIterator<Item = String>) -> Self {
        self.extra_imports.extend(fqns);
        self
    }
}

/// A top-level (or member-level, for `Raw`) declaration.
#[derive(Clone, Debug)]
pub enum KtDecl {
    Class(KtClass),
    Fun(KtFun),
    FunInterface(KtFunInterface),
    Property(KtProperty),
    TypeAlias {
        vis: KtVis,
        name: String,
        target: KtType,
    },
    /// Pre-rendered code at declaration position. `name` is the identity
    /// used for duplicate detection during merge.
    Raw {
        name: String,
        code: KtCode,
    },
}

impl KtDecl {
    /// Identity for duplicate detection within a merged package.
    pub fn name(&self) -> &str {
        match self {
            KtDecl::Class(c) => &c.name,
            KtDecl::Fun(f) => &f.name,
            KtDecl::FunInterface(i) => &i.name,
            KtDecl::Property(p) => &p.name,
            KtDecl::TypeAlias { name, .. } => name,
            KtDecl::Raw { name, .. } => name,
        }
    }
}

impl From<KtClass> for KtDecl {
    fn from(c: KtClass) -> Self {
        KtDecl::Class(c)
    }
}
impl From<KtFunInterface> for KtDecl {
    fn from(i: KtFunInterface) -> Self {
        KtDecl::FunInterface(i)
    }
}
impl From<KtFun> for KtDecl {
    fn from(f: KtFun) -> Self {
        KtDecl::Fun(f)
    }
}
impl From<KtProperty> for KtDecl {
    fn from(p: KtProperty) -> Self {
        KtDecl::Property(p)
    }
}

/// A `fun interface` (SAM) declaration: exactly one abstract method.
///
/// The method is a [`KtFun`] rendered without a body ([`KtBody::None`]); its
/// JNI-callable JVM name is the method's `name` verbatim — keep the interface
/// and the method `public` and its params free of `@JvmInline` value classes,
/// or Kotlin mangles the JVM method name and native `GetMethodID` fails at
/// runtime.
#[derive(Clone, Debug)]
pub struct KtFunInterface {
    pub vis: KtVis,
    pub name: String,
    /// Type parameters with variance as written, e.g. `["out R"]`.
    pub type_params: Vec<String>,
    pub kdoc: Option<String>,
    /// The single abstract method.
    pub method: KtFun,
}

impl KtFunInterface {
    pub fn new(name: impl Into<String>, method: KtFun) -> Self {
        Self {
            vis: KtVis::Default,
            name: name.into(),
            type_params: Vec::new(),
            kdoc: None,
            method,
        }
    }
    pub fn vis(mut self, v: KtVis) -> Self {
        self.vis = v;
        self
    }
    pub fn type_param(mut self, p: impl Into<String>) -> Self {
        self.type_params.push(p.into());
        self
    }
    pub fn kdoc(mut self, d: impl Into<String>) -> Self {
        self.kdoc = Some(d.into());
        self
    }
}

/// The kind of class-like declaration.
#[derive(Clone, Debug)]
pub enum KtClassKind {
    Plain,
    Abstract,
    Data,
    /// Enum class with its entries.
    Enum(Vec<KtEnumEntry>),
    /// `@JvmInline value class` (the annotation is added by the renderer).
    ValueInline,
    Object,
    /// `companion object` (only valid as [`KtClass::companion`]).
    Companion,
    /// A plain `interface` — members with no body render as abstract
    /// signatures; no ctor params.
    Interface,
    /// A `sealed interface` — an exhaustive set of alternatives whose
    /// implementations are nested inside it as [`Self::Data`] classes and
    /// [`Self::DataObject`]s.
    SealedInterface,
    /// A `data object` — the singleton counterpart of a `data class`, for an
    /// alternative that carries no payload.
    DataObject,
}

#[derive(Clone, Debug)]
pub struct KtEnumEntry {
    pub name: String,
    /// Constructor arguments as raw Kotlin text: `NAME(0)`.
    pub args: Option<KtCode>,
}

impl KtEnumEntry {
    /// An entry with no constructor arguments.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            args: None,
        }
    }
    /// An entry with constructor arguments as raw Kotlin text.
    pub fn with_args(name: impl Into<String>, args: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            args: Some(KtCode::new().line(args.into())),
        }
    }
}

/// Primary-constructor parameter, optionally a `val`/`var` property.
#[derive(Clone, Debug)]
pub struct KtCtorParam {
    pub name: String,
    pub ty: KtType,
    /// `None` = plain ctor param; `Some(false)` = `val`, `Some(true)` = `var`.
    pub prop: Option<bool>,
    /// Render the `override` modifier (`override val id: Long`) — the
    /// property implements an abstract of a supertype interface.
    pub overrides: bool,
    pub vis: KtVis,
    pub default: Option<KtCode>,
    pub annotations: Vec<String>,
}

impl KtCtorParam {
    pub fn new(name: impl Into<String>, ty: KtType) -> Self {
        Self {
            name: name.into(),
            ty,
            prop: None,
            overrides: false,
            vis: KtVis::Default,
            default: None,
            annotations: Vec::new(),
        }
    }
    pub fn val(mut self) -> Self {
        self.prop = Some(false);
        self
    }
    /// Mark the property as overriding a supertype-interface abstract.
    pub fn overrides(mut self) -> Self {
        self.overrides = true;
        self
    }
    pub fn var(mut self) -> Self {
        self.prop = Some(true);
        self
    }
    pub fn vis(mut self, v: KtVis) -> Self {
        self.vis = v;
        self
    }
    pub fn default(mut self, d: impl Into<String>) -> Self {
        self.default = Some(KtCode::new().line(d.into()));
        self
    }
    pub fn annotation(mut self, a: impl Into<String>) -> Self {
        self.annotations.push(a.into());
        self
    }
}

/// A class / object / enum / data / value-class declaration.
#[derive(Clone, Debug)]
pub struct KtClass {
    pub kind: KtClassKind,
    pub name: String,
    pub vis: KtVis,
    pub annotations: Vec<String>,
    pub kdoc: Option<String>,
    pub ctor_params: Vec<KtCtorParam>,
    /// Supertypes with optional constructor-argument text:
    /// `(NativeHandle, Some("initialPtr"))` → `: NativeHandle(initialPtr)`;
    /// `(AutoCloseable, None)` → `: AutoCloseable`.
    pub supertypes: Vec<(KtType, Option<KtCode>)>,
    pub members: Vec<KtDecl>,
    pub companion: Option<Box<KtClass>>,
}

impl KtClass {
    pub fn new(kind: KtClassKind, name: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
            vis: KtVis::Default,
            annotations: Vec::new(),
            kdoc: None,
            ctor_params: Vec::new(),
            supertypes: Vec::new(),
            members: Vec::new(),
            companion: None,
        }
    }
    pub fn object_(name: impl Into<String>) -> Self {
        Self::new(KtClassKind::Object, name)
    }
    pub fn companion_object() -> Self {
        Self::new(KtClassKind::Companion, "")
    }

    pub fn vis(mut self, v: KtVis) -> Self {
        self.vis = v;
        self
    }
    pub fn annotation(mut self, a: impl Into<String>) -> Self {
        self.annotations.push(a.into());
        self
    }
    pub fn kdoc(mut self, d: impl Into<String>) -> Self {
        self.kdoc = Some(d.into());
        self
    }
    pub fn ctor_param(mut self, p: KtCtorParam) -> Self {
        self.ctor_params.push(p);
        self
    }
    pub fn supertype(mut self, ty: KtType, ctor_args: Option<&str>) -> Self {
        self.supertypes
            .push((ty, ctor_args.map(|s| KtCode::new().line(s.to_string()))));
        self
    }
    pub fn member(mut self, d: impl Into<KtDecl>) -> Self {
        self.members.push(d.into());
        self
    }
    pub fn companion(mut self, c: KtClass) -> Self {
        self.companion = Some(Box::new(c));
        self
    }
}

/// A function body.
#[derive(Clone, Debug, Default)]
pub enum KtBody {
    /// No body (`external` / `abstract` declarations).
    #[default]
    None,
    /// Single-expression body: `= <expr>`.
    Expr(KtCode),
    /// Block body: `{ … }`.
    Block(KtCode),
}

/// A function declaration (top-level or member).
#[derive(Clone, Debug)]
pub struct KtFun {
    pub name: String,
    pub vis: KtVis,
    /// Modifier keywords in render order, e.g. `external`, `inline`,
    /// `override`, `abstract`, `operator`.
    pub modifiers: Vec<String>,
    pub annotations: Vec<String>,
    pub kdoc: Option<String>,
    /// Generic type-variable names: `["R"]` → `fun <R> …`.
    pub generics: Vec<String>,
    pub params: Vec<KtParam>,
    pub ret: Option<KtType>,
    pub body: KtBody,
}

impl KtFun {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            vis: KtVis::Default,
            modifiers: Vec::new(),
            annotations: Vec::new(),
            kdoc: None,
            generics: Vec::new(),
            params: Vec::new(),
            ret: None,
            body: KtBody::None,
        }
    }

    pub fn vis(mut self, v: KtVis) -> Self {
        self.vis = v;
        self
    }
    pub fn modifier(mut self, m: impl Into<String>) -> Self {
        self.modifiers.push(m.into());
        self
    }
    pub fn annotation(mut self, a: impl Into<String>) -> Self {
        self.annotations.push(a.into());
        self
    }
    pub fn kdoc(mut self, d: impl Into<String>) -> Self {
        self.kdoc = Some(d.into());
        self
    }
    pub fn generic(mut self, g: impl Into<String>) -> Self {
        self.generics.push(g.into());
        self
    }
    pub fn param(mut self, p: KtParam) -> Self {
        self.params.push(p);
        self
    }
    pub fn returns(mut self, ty: KtType) -> Self {
        self.ret = Some(ty);
        self
    }
    pub fn body(mut self, c: KtCode) -> Self {
        self.body = KtBody::Block(c);
        self
    }
    pub fn expr_body(mut self, c: KtCode) -> Self {
        self.body = KtBody::Expr(c);
        self
    }
}

/// A function parameter with an optional default-value expression.
#[derive(Clone, Debug)]
pub struct KtParam {
    pub name: String,
    pub ty: KtType,
    pub default: Option<KtCode>,
}

impl KtParam {
    pub fn new(name: impl Into<String>, ty: KtType) -> Self {
        Self {
            name: name.into(),
            ty,
            default: None,
        }
    }
    pub fn default(mut self, d: impl Into<String>) -> Self {
        self.default = Some(KtCode::new().line(d.into()));
        self
    }
}

/// A property declaration (top-level or member).
#[derive(Clone, Debug)]
pub struct KtProperty {
    pub name: String,
    pub ty: Option<KtType>,
    /// The initializer or the delegate — **never both**. The exclusion used to
    /// be two `Option<String>` fields plus a doc comment and a `debug_assert`;
    /// it is now a sum, so the illegal state is unrepresentable.
    pub value: KtPropertyValue,
    pub mutable: bool,
    pub vis: KtVis,
    /// Inline annotations rendered before the keyword: `@Volatile internal var …`.
    pub annotations: Vec<String>,
    /// Keyword modifiers rendered between visibility and `val`/`var`
    /// (`open`, `final override`, …).
    pub modifiers: Vec<String>,
    pub kdoc: Option<String>,
    /// Accessor code rendered after the property declaration.
    pub accessors: Option<KtCode>,
}

impl KtProperty {
    pub fn val(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ty: None,
            value: KtPropertyValue::None,
            mutable: false,
            vis: KtVis::Default,
            annotations: Vec::new(),
            modifiers: Vec::new(),
            kdoc: None,
            accessors: None,
        }
    }
    pub fn var(name: impl Into<String>) -> Self {
        Self {
            mutable: true,
            ..Self::val(name)
        }
    }
    pub fn ty(mut self, t: KtType) -> Self {
        self.ty = Some(t);
        self
    }
    pub fn initializer(mut self, i: impl Into<String>) -> Self {
        self.value = KtPropertyValue::Initializer(KtCode::new().line(i.into()));
        self
    }
    pub fn delegate(mut self, d: impl Into<String>) -> Self {
        self.value = KtPropertyValue::Delegate(KtCode::new().line(d.into()));
        self
    }
    pub fn vis(mut self, v: KtVis) -> Self {
        self.vis = v;
        self
    }
    pub fn annotation(mut self, a: impl Into<String>) -> Self {
        self.annotations.push(a.into());
        self
    }
    pub fn modifier(mut self, m: impl Into<String>) -> Self {
        self.modifiers.push(m.into());
        self
    }
    pub fn kdoc(mut self, d: impl Into<String>) -> Self {
        self.kdoc = Some(d.into());
        self
    }
    pub fn accessors(mut self, c: KtCode) -> Self {
        self.accessors = Some(c);
        self
    }
}
