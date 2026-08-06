# Catching bad Kotlin at generation time

> **Status: implemented.** Parts A, B, C, D and E landed as the PR chain under
> the umbrella. This document is the design it was built from; it is kept as the
> record of *why* each check exists and, just as importantly, why the ones that
> are absent were left out. The one item still open is the JVM-erasure check,
> deliberately deferred — see below.

## The problem

`kotlin-codegen` builds a description of Kotlin source — classes, functions,
properties — and renders it to `.kt` text. A *program* writes that description,
so the mistakes are program mistakes: a name derived from a Rust field that
happens to be `object`, two generated classes that mangle to the same name, a
branch that built an `object` where it meant a `data class`.

None of that is caught here today. It surfaces later, when the Kotlin compiler
runs — often in a different build, in a different repository, against a
generated file that gives no hint about what produced it.

This document proposes what to catch, what to deliberately *not* catch, and how
to keep the checking out of the way of the generation code.

## Where we draw the line

We are not reimplementing the Kotlin compiler. Two rules decide everything
below:

1. **Only what the model proves.** A check may use the declaration description
   and nothing else — no type resolution, no parsing of body text. If answering
   the question needs to know whether `io.zenoh.ZSession` exists, it's out.
2. **No false positives, ever.** A check that occasionally fires on correct
   output is worse than no check, because the first false alarm teaches people
   to switch the checks off. When in doubt, leave it to `kotlinc`.

Everything that fails those rules — does the type exist, is the body text valid
Kotlin, is a call ambiguous at the call site — stays the compiler's job.

---

## Part A — Make bad shapes impossible to build

Before writing any checks, it's worth asking which mistakes shouldn't be
*expressible*. A check that can never fire because the type system rejects the
input is strictly better than one that runs at generation time.

Today `KtClass` is one struct with a `kind` tag, and every field applies to
every kind:

```rust
pub struct KtClass {
    pub kind: KtClassKind,      // Plain | Abstract | Data | Enum | ValueInline
                                // | Object | Companion | Interface | ...
    pub ctor_params: Vec<KtCtorParam>,
    pub supertypes: Vec<(KtType, Option<KtCode>)>,
    pub companion: Option<Box<KtClass>>,
    // ...
}
```

That single shape is the source of most of the "wrong shape" problems. An
`object` has no constructor, but `ctor_params` is sitting right there and the
renderer will happily print it.

Five changes remove whole categories of error.

### A1. The class kind carries its own payload

Instead of a tag plus universal fields, each kind holds exactly the data that
kind can have:

```rust
pub enum KtClassKind {
    Class  { modifier: Option<ClassModifier>,  // Abstract | Open | Sealed
             ctor: Vec<KtCtorParam> },
    Data   { ctor: NonEmpty<KtCtorParam> },    // Kotlin requires >= 1
    Value  { field: KtCtorParam },             // Kotlin requires exactly 1
    Enum   { ctor: Vec<KtCtorParam>,
             entries: Vec<KtEnumEntry> },
    Object,                                    // no constructor field at all
    DataObject,
    Interface,
    SealedInterface,
}
```

This makes four errors unrepresentable rather than merely detectable:

- `object Foo(x: Int)` — objects and interfaces no longer have anywhere to put
  constructor parameters.
- `data class Foo` with no fields.
- `value class Foo` with zero or two-plus fields.
- `interface Foo(x: Int)`.

It also folds `Plain`/`Abstract` into one variant with a modifier, which is
where `open` and `sealed` belong too — neither is expressible today.

### A2. A companion object stops being a class kind

`KtClassKind::Companion` is documented as "only valid as `KtClass::companion`".
Nothing enforces that, so a companion object can be built as a top-level
declaration and rendered into a file where it is meaningless.

Give it its own type:

```rust
pub struct KtCompanion {
    name: Option<String>,      // None = anonymous `companion object { }`
    members: Vec<KtDecl>,
    vis: KtVis,
}
```

Now a companion can only exist where a companion is allowed. As a bonus this
removes a stringly-typed sentinel: today an anonymous companion is signalled by
the *empty string* as its name, which the renderer special-cases.

### A3. At most one constructed superclass

Kotlin lets a class construct one superclass and implement any number of
interfaces. The model stores an undifferentiated list where any number of
entries may carry constructor arguments, so `class A : B(x), C(y)` — which
Kotlin rejects — renders happily:

```rust
// today
pub supertypes: Vec<(KtType, Option<KtCode>)>,

// proposed
pub struct KtSupertypes {
    superclass: Option<(KtType, Option<KtCode>)>,   // at most one
    interfaces: Vec<KtType>,                        // never constructed
}
```

with builders `.extends(ty, args)` and `.implements(ty)`. In the one real
consumer, every class already has at most one constructed supertype, so this
matches how the model is actually used.

### A4. A `fun interface` method has no body

A `fun interface` (Kotlin's single-abstract-method interface) must have exactly
one *abstract* method. The model stores it as a full `KtFun`, which can carry a
body — and the renderer prints the body, producing an interface with no abstract
method at all.

Split the signature out from the definition:

```rust
pub struct KtFunSig {   // name, generics, params, return type, kdoc
    // no body, no modifiers
}
pub struct KtFunInterface { method: KtFunSig, /* ... */ }
```

`KtFunSig` earns its keep twice over: it is also exactly what an interface
member or an abstract member is. The consumer currently has a hand-written
helper that takes a `KtFun` and strips its body and modifiers to make one; that
becomes a typed conversion.

### A5. "No body" says why

A function body today is `None | Expr | Block`, with `external` living in a
free-form `Vec<String>` of modifier keywords. So `external fun f(): Int { ... }`
— a function that is both external and has a body — is representable and wrong.

```rust
pub enum KtFunBody {
    Expr(KtCode),
    Block(KtCode),
    External,        // `external fun f()` — no body by definition
    None,            // abstract by position: interface or abstract-class member
}
```

`External` moving out of the modifier list is the win. `None` has to stay,
because whether a body-less function is legal depends on *where* it sits — an
interface member needs no keyword — and position isn't something a type can
capture here. That one remains a runtime check.

### What is deliberately *not* fixed structurally

Not every illegal state is worth designing away. Two we should leave alone:

- **A property with no type, no value and no accessors** (`val x` on its own).
  The legal combinations — type only, value only, type and value, type and
  delegate, type and accessors — are varied enough that encoding "at least one
  of three" in the type system produces an API nobody wants to use. Cheap
  runtime check instead.
- **Enum entries missing constructor arguments** when the enum class declares
  constructor parameters. This is agreement *between* two fields, and the
  arguments are raw text whose arity we can't verify anyway. Runtime check.

---

## Part B — What the validator still has to do

After Part A, what's left is everything that is inherently non-local — it
depends on a name, or on other declarations, not on one declaration's shape.

### B1. Names that aren't valid Kotlin

Your generator derives a name from somewhere else and produces `my-field`,
`2fast`, `object`, or an empty string. The renderer writes it out verbatim.

Check every name the model holds: classes, functions, parameters, constructor
parameters, properties, enum entries, `fun interface`s, type aliases, generic
type variables, and the file's package. It's a pure string predicate — no
context, no false positives.

The crate does none of this today.

### B2. Two declarations with the same name in the same place

Kotlin won't accept two classes called `Session` in one package, or two
`val timeout` in one class body. Generators hit this constantly, because names
are derived and two different sources can mangle to the same result.

There *is* a check for this today, in `merge_files`, and it has three problems:

- **It doesn't check `fun interface` at all.** Two identically named ones merge
  into a broken file silently.
- **It never looks inside class bodies.** This matters more than it sounds: in
  the real generated output, functions overwhelmingly live inside classes and
  objects. One generated file has 43 functions and none at top level; another
  has 24 and none at top level. The existing check looks almost exactly where
  the problem isn't.
- **It doesn't check functions**, on the reasoning that same-named functions
  might be overloads. True — but only if their parameter types differ. Two
  functions with the same name *and* the same parameter types are a
  redeclaration, and nothing notices.

The fix is to walk the whole tree — the file, then each class body, then each
companion body — treating each as its own scope, and to keep three separate
tallies inside a scope, because Kotlin does:

| Namespace | Holds | Rule |
|---|---|---|
| Types | classes, `fun interface`s, type aliases, nested classes, a *named* companion object | unique by name |
| Values | properties, `val`/`var` constructor parameters | unique by name |
| Functions | functions | unique by name **and parameter types** |

A named companion object belongs in the type namespace of the class holding it,
because `class Factory` alongside `companion object Factory` is a
redeclaration. An *anonymous* one is deliberately left out: `Companion` is a
name this crate supplies rather than one the model declares, so treating it as
a declaration could fire on a generator that manages the collision itself by
renaming the companion.

**A limitation to write down:** the crate has no type resolver, so it compares
types as *written*. `io.p.Foo` and `Foo` look different to it even when they're
the same type. It will therefore miss some duplicates. That's fine — it's a net,
not a proof, and a net that never catches a fish it shouldn't.

### B3. The shape checks Part A couldn't remove

- A property with neither type, value, nor accessors.
- An enum whose class takes constructor parameters but whose entries supply
  none.
- A body-less function that isn't an interface or abstract-class member.

### Not now: JVM-level collisions

Kotlin compiles to the JVM, where generics are erased. `fun f(x: List<String>)`
and `fun f(x: List<Int>)` are two Kotlin functions but one JVM method, and
`kotlinc` rejects the pair as a "platform declaration clash".

Catching this needs a Kotlin-to-JVM type mapping (`Int` → `int`, `Int?` →
`java.lang.Integer`, generics → `Object`, lambdas → `kotlin.FunctionN`). That
mapping is genuine Kotlin-platform knowledge and arguably belongs in this crate.
But there are subtle corners — `@JvmInline value class` parameters make the
compiler mangle the JVM method name, which changes the answer — and a
half-correct version is worse than none. `prebindgen-jni` already implements
this correctly for its own surface. Revisit later as an opt-in check.

---

## Part C — Utilities the crate should expose

These are the primitives any program generating Kotlin needs. `prebindgen-jni`
has private copies of the first three; anyone else would have to write them
again.

- **`is_valid_kotlin_ident(&str) -> bool`** — non-empty, starts with a letter or
  `_`, continues with letters/digits/`_`, and isn't one of Kotlin's ~30 hard
  keywords.
- **`mangle_kotlin_ident(&str) -> String`** — deterministic and idempotent:
  `my-field` → `my_field`, `2fast` → `_2fast`, `object` → `object_`, `""` → `_`.
  The single most-needed function when generating Kotlin from another language,
  because your names come from somewhere else and some are always illegal.
- **`mangle_kotlin_package(&str) -> String`** — the same, per dot-separated
  segment, dropping empty segments.
- **`escape_kotlin_ident(&str) -> String`** — the *other* strategy Kotlin
  offers: backticks (`` `object` ``). Mangling changes the name; escaping keeps
  it. Which one you want is the caller's business, so offer both. Nobody has
  this today.
- **`is_kotlin_hard_keyword(&str) -> bool`**.

Putting these here rather than in a consumer also makes checking *total*: today
`prebindgen-jni` validates the names it derives, but a name arriving by any
other route — a user-supplied override, a hand-built function — is never
checked. The crate that writes the file is the right place to check.

**Two items are already written but unreachable:** `KOTLIN_BANNER` (the
`// Auto-generated by …` header) and `merged_file_path` (where a package's file
lands on disk) are both marked `pub` but sit in private modules and were never
re-exported. Oversight — export them.

---

## Part D — What to relax

Three current behaviours are stricter than they should be.

**`class Foo` and `val Foo` in the same package are rejected — but Kotlin allows
them.** The existing duplicate check pools classes, type aliases *and*
properties into one set of names. Kotlin keeps types and values in separate
namespaces, so a class and a top-level property may share a name. This is a live
false positive, and the three-namespace split in B2 fixes it as a side effect.

**Generation dies on the first problem.** `merge_files` returns an error the
moment it finds one duplicate. For a code generator that's a bad loop: fix one
name, rerun the build, find the next. Collect all diagnostics and report them
together.

**Nothing is downgradable.** Every check is hard-wired fatal. This crate is
published and has a live consumer that regenerates on every build; a new check
that turns out to fire on legitimate output would leave that consumer no option
but to pin an old version. Each check should have an identity, and consumers
should be able to set it to error, warn, or off — default everything to error,
but provide the escape hatch.

One thing to **leave alone**: when two different classes share a short name in
one file, the import machinery silently renders the loser fully qualified rather
than complaining. That's correct — it repairs the problem instead of reporting
it. The one place it *is* a hard error is for names referenced only from raw
body text, and that's right too, because the raw text already says `Foo` and
can't be repaired after the fact. Worth documenting as deliberate so nobody
"fixes" it later.

---

## How it stays out of the way

The crate's style is infallible chained builders —
`KtClass::new(...).vis(...).member(...)`. Validation must not turn that into a
chain of `Result`s.

So: **the model stays a dumb data structure and validation is a separate
read-only pass over it.** One new module. The model, renderer and code builder
gain nothing at all.

- Validation returns a **list of diagnostics**, each carrying which check fired,
  how severe, and where — a path like
  `io.zenoh.jni.session/ZSession/Companion`, so a problem can be located without
  the source positions we don't have.
- It runs on the **write path** (`merge_files`, `write_files`), not the render
  path. `render()` stays infallible: rendering a knowingly-broken model is
  exactly what you want when debugging a generator.
- It's also callable directly, for consumers that render a file themselves.

**A rollout that can't break the downstream build:** ship with every check set to
*warn*, regenerate the real consumer's output, confirm it comes out clean, then
flip the default to *error*. Anything unexpected shows up as a warning rather
than as a broken build in another repository.

---

## Order of work

Part A first. Every shape it makes unrepresentable is a check that never has to
be written, so doing it first shrinks Part B. This is the order the chain
followed:

1. **A — structural changes.** Class-kind payloads, companion type, supertype
   split, `KtFunSig`, `KtBody::External`.
2. **C — utilities.** Identifier predicate, mangler, escaper, package mangler;
   export the two unreachable items.
3. **E1 — diagnostics plumbing and policy**, moved ahead of the checks that
   need it, taking the two pre-existing checks with it.
4. **B1 — name validity**, on top of C.
5. **B2 — scope and namespace rewrite.** Also fixes the Part D false positive.
6. **B3 — remaining shape checks.**
7. **E2 — `warn_all` for gradual adoption**, plus docs.

## Effect on `prebindgen-jni`

It is the only consumer, and it uses the crate through a local path dependency,
so the migration lands in the same working session. Measured against the current
source, Part A touches:

- 9 sites constructing a `KtClassKind`
- 12 sites setting supertypes (8 builder calls, 4 direct field pushes) — all but
  three pass no constructor arguments, so the `extends`/`implements` split maps
  cleanly
- 5 sites building a companion object
- 5 sites passing `"external"` as a modifier string

Part C lets it delete its private `is_valid_kotlin_ident`, `mangle_kotlin_ident`
and `mangle_package`, along with the keyword table — and removes the risk of the
two crates drifting on what counts as a valid name.

Verification for the whole umbrella is concrete: `zenoh-flat-jni` regenerates its
committed Kotlin on every `cargo build`, so a clean regeneration with an
unchanged diff proves nothing broke.
