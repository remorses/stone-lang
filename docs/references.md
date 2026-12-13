# Stone reference study: Cedar, ruff parser, Mojo

Sources (fresh clones, 2026-12-13):
- Cedar: `/Users/morse/.opensrc/repos/github.com/cedar-policy/cedar/main` (call `$CEDAR`)
- Ruff: `/Users/morse/.opensrc/repos/github.com/astral-sh/ruff/main` (call `$RUFF`)
- Modular: `/Users/morse/.opensrc/repos/github.com/modular/modular/main` (call `$MOD`)

---

## 1. Cedar

### 1.1 Crate layout (current main)

```
cedar-policy-core/      ast, parser (LALRPOP), evaluator, entities, authorizer,
                        validator/ (typechecker lives INSIDE core now), est, tpe
cedar-policy-symcc/     symbolic compiler Expr -> Term -> SMT-LIB; solver process
cedar-policy/           public API wrapper
cedar-policy-cli, -formatter, -language-server, -wasm, cedar-testing
```

Note: there is no separate `cedar-policy-validator` crate any more.
It is `$CEDAR/cedar-policy-core/src/validator/`.
`cedar-policy-symcc/src/symcc.rs` says it is "as straightforward a translation as possible" of the Lean model (`cedar-spec/cedar-lean/Cedar/SymCC.lean`).
So the design is formally proven sound and complete. Copy the shape.

### 1.2 Core: AST

`$CEDAR/cedar-policy-core/src/ast/expr.rs`.
One recursive enum. `Arc` children make clone O(1). Every node has a source loc and generic data `T`.
The typechecker returns `Expr<Option<Type>>`: the same tree with a type on each node.

```rust
pub struct Expr<T = ()> { expr_kind: ExprKind<T>, source_loc: Option<Loc>, data: T }
pub enum ExprKind<T = ()> {
    Lit(Literal), Var(Var), Slot(SlotId), Unknown(Unknown),
    If  { test_expr: Arc<Expr<T>>, then_expr: Arc<Expr<T>>, else_expr: Arc<Expr<T>> },
    And { left, right }, Or { left, right },
    UnaryApp  { op: UnaryOp,  arg: Arc<Expr<T>> },
    BinaryApp { op: BinaryOp, arg1, arg2 },
    ExtensionFunctionApp { fn_name: Name, args: Arc<Vec<Expr<T>>> },
    GetAttr { expr, attr: SmolStr }, HasAttr { expr, attr },
    Like { expr, pattern: Pattern }, Is { expr, entity_type },
    Set(..), Record(..),
}
```

`UnaryOp = Not | Neg | IsEmpty`.
`BinaryOp = Eq | Less | LessEq | Add | Sub | Mul | In | Contains | ContainsAll | ContainsAny | GetTag | HasTag`.
`ast/ops.rs` documents "Argument must have Long type" per op. Do the same.
`$CEDAR/cedar-policy-core/src/expr_builder.rs` has an `ExprBuilder` trait.
Parser, tests and typechecker all build `Expr` through it, so a node has one constructor.

Takeaways for Stone:
- Use one `ExprKind` enum with `{ kind, span, ty }`. Fill `ty` in at type check, or keep a separate typed IR.
- `and`/`or` are separate variants (short-circuit). They are not `BinaryOp`.
- `Value` (`ast/value.rs`) is separate from `Expr`: `ValueKind = Lit | Set | Record(Arc<BTreeMap<SmolStr, Value>>) | ExtensionValue`.

### 1.3 Core: parser (LALRPOP)

Files: `parser/grammar.lalrpop`, `parser/cst.rs`, `parser/cst_to_ast.rs`, `parser/err.rs`, `parser/loc.rs`, `parser/node.rs`. `build.rs` runs `lalrpop::Configuration::new().process_dir("src/")`.

Pipeline is text -> CST -> AST. Two stages:
1. LALRPOP (built-in regex lexer) builds a loose CST. Every node is `Node<Option<T>>` (a node is `None` when error recovery dropped it).
2. `cst_to_ast` does the semantic checks and builds the AST. It gives the good errors (see `ToASTErrorKind`).

Lexer is a `match { ... }` block of regexes in the grammar:

```
match {
    r"\s*" => { },                 // skip whitespace
    r"//[^\n\r]*[\n\r]*" => { },   // skip comments
    "true" => TRUE, "if" => IF, "permit" => PERMIT, ...
    r"[_a-zA-Z][_a-zA-Z0-9]*" => IDENTIFIER,
    r"[0-9]+" => NUMBER,           // negative literals are Neg ops
    r#""(\\.|[^"\\])*""# => STRINGLIT,
    "==", "!=", "<", "<=", "&&", "||", ...
}
```

Error recovery uses LALRPOP `!`:

```
<l:@L> <err:!> ";" <r:@R> => { errors.push(err); Node::with_source_loc(None, Loc::new(l..r, src.clone())) }
```

Grammar threads `errors: &mut Vec<RawErrorRecovery>` and `src: &SourceText` as grammar parameters.
Precedence is in the grammar as stacked rules: `Or > And > Relation > Add > Mult > Unary > Member > Primary`. See `cst.rs`: `Or{initial, extended: Vec<And>}`.
Entry points in `parser.rs`: `parse_policyset`, `parse_expr`, `parse_policy`... They all return `Result<_, ParseErrors>`.

Takeaway: Stone needs INDENT/DEDENT, so LALRPOP's built-in lexer does not fit. Use a hand lexer (ruff style, below).
Do copy: a CST->AST split is optional for a small language.
Do copy: `Loc` on every node, and `ParseErrors` as a list.

### 1.4 Core: evaluator and errors

`$CEDAR/cedar-policy-core/src/evaluator.rs` and `evaluator/err.rs`.
Evaluator holds the request and an entity store.

```rust
pub struct Evaluator<'e> { principal, action, resource, context: PartialValue, entities: &'e Entities, extensions, ... }
pub fn interpret(&self, e: &Expr, slots: &SlotEnv) -> Result<Value>
fn partial_interpret_internal(&self, expr: &Expr, slots: &SlotEnv) -> Result<PartialValue>
```

Pattern: one wrapper `partial_interpret` calls `_internal`, then stamps the source loc on the value or on the error if the error has none. So no match arm sets a loc.
Short-circuit is exact:

```rust
ExprKind::And { left, right } => match self.partial_interpret(left, slots)? {
    PartialValue::Value(v) => if v.get_as_bool()? {
        match self.partial_interpret(right, slots)? { Value(v) => Ok(v.get_as_bool()?.into()), ... }
    } else { Ok(false.into()) }, ...
```

Errors are one enum with a struct per variant (`EvaluationError::EntityDoesNotExist(#[from] evaluation_errors::EntityDoesNotExistError)`...).
Derive `thiserror::Error` and `miette::Diagnostic`. Fields are private. Each error carries `source_loc`.

Takeaway: Cedar's runtime error is a value, `Result<Value, EvaluationError>`. The symbolic side models the same thing as "None" (see 1.6).
Stone should define the concrete interpreter and SMT compiler with the same partiality (overflow, missing key, div by zero = error).

### 1.5 Validator (typechecker)

`$CEDAR/cedar-policy-core/src/validator/`: `typecheck.rs`, `typecheck/typecheck_answer.rs`, `types.rs`, `diagnostics.rs`, `schema.rs`.

Types (`types.rs`):

```rust
pub enum Type {
    Never,                                  // bottom
    Bool(BoolType),                         // AnyBool | True | False (singleton types)
    Long, String,
    Entity(EntityKind),
    Set { element_type: Option<Arc<Type>> },   // None = "any set", only in subtype checks
    Record { attrs: Attributes, open_attributes: OpenTag },
    ExtensionType { name: Name },
}
```

`Attributes` map attr -> `AttributeType { attr_type, is_required }`.
Subtyping and least-upper-bound (LUB) exist. `if` branches use LUB.
`True`/`False` types let `if true then a else b` skip a branch.

Entry: `Typechecker::new(&schema, ValidationMode::Strict|Permissive).typecheck_policy(...)`.
Core recursion:

```rust
fn typecheck<'b>(&self, prior_capability: &CapabilitySet<'b>, e: &'b Expr,
                 type_errors: &mut Vec<ValidationError>) -> TypecheckAnswer<'b>
```

```rust
enum TypecheckAnswer<'a> {
    TypecheckSuccess { expr_type: Expr<Option<Type>>, expr_capability: CapabilitySet<'a> },
    TypecheckFail    { expr_recovery_type: Expr<Option<Type>> },  // keep going, still typed
    RecursionLimit,
}
```

Key design points to copy:
- Errors go to a `&mut Vec<ValidationError>` out-param, not `Result`. One bad node does not stop the pass.
- `TypecheckFail` still carries a recovery type (for example `&&` is always Bool). This avoids cascade errors.
- Helper `expect_type(prior_cap, expr, expected, errors, |_| None)` and `.then_typecheck(|typ, cap| ...)` chain sub-results.
- Flow typing via capabilities: `a has b && a.b` is accepted. Capability = set of (expr, attr) known present. `&&` passes left's capability to right. `if` passes the test's capability into `then` only. Stone can use this for `x is not None and x.value`.
- Stack guard: `stacker::remaining_stack()` returns `RecursionLimit`.

`ValidationError` (`diagnostics.rs`): `UnrecognizedEntityType`, `UnrecognizedActionId`, `UnexpectedType`, `IncompatibleTypes`, `UnsafeAttributeAccess`, `UnsafeOptionalAttributeAccess`, `UndefinedFunction`, `WrongNumberArguments`... Each is a struct with source loc + policy id, `thiserror` + `miette::Diagnostic`.

### 1.6 SymCC: the SMT compiler (most important)

Dir: `$CEDAR/cedar-policy-symcc/src/symcc/`. Sizes: `term.rs` 464, `compiler.rs` 1708, `encoder.rs` 1088, `factory.rs` 830, `verifier.rs` 244, `solver.rs` 519, `env.rs` 650, `smtlib_script.rs` 154.

Pipeline:

```
typed Expr ──compile(expr, SymEnv)──▶ Term   (simply typed IR, always type Option<T>)
policies   ──verifier.rs──▶ Asserts = Vec<Term>   (unsat  <=>  property holds)
Asserts ──Encoder (encoder.rs)──▶ SMT-LIB text streamed to solver stdin
solver (cvc5 process; z3 may work for a subset) ──▶ sat | unsat | unknown (+ model)
model ──decoder.rs──▶ Interpretation (counterexample request/entities)
```

#### Term datatype (`term.rs`, `term_type.rs`, `op.rs`)

```rust
pub struct TermVar { pub id: SmolStr, pub ty: TermType }

pub enum TermPrim { Bitvec(BitVec), Bool(bool), Entity(EntityUID), Ext(Ext), String(SmolStr) }

pub enum Term {
    App { op: Op, args: ArcOrd<Vec<Term>>, ret_ty: TermType },  // typed application
    None(TermType),                       // Option none (carries inner type)
    Prim(TermPrim),
    Record(ArcOrd<BTreeMap<Attr, Term>>),
    Set { elts_ty: TermType, elts: ArcOrd<BTreeSet<Term>> },
    Some(ArcOrd<Term>),
    Var(TermVar),
}

pub enum TermType {
    Option { ty }, Bitvec { n: Width }, Bool, Entity { ety }, Ext { xty }, String,
    Record { rty: ArcOrd<BTreeMap<Attr, TermType>> }, Set { ty },
}

pub enum Op {   // alphabetical on purpose: derived Ord must match the Lean model
    And, Or, Not, Eq, Ite,
    Bvadd, Bvsub, Bvmul, Bvneg, Bvsdiv, Bvsrem, Bvslt, Bvsle, Bvult, Bvule, Bvshl, Bvlshr,
    Bvnego, Bvsaddo, Bvssubo, Bvsmulo,          // signed overflow predicates
    OptionGet, RecordGet(Attr),
    SetMember, SetSubset, SetInter,
    StringLike(OrdPattern), Uuf(ArcOrd<Uuf>), ZeroExtend(u32), Ext(ExtOp),
}
pub struct Uuf { pub id: SmolStr, pub arg: TermType, pub out: TermType }  // uninterpreted unary fn
```

Design rules:
- `Long` = 64-bit `BitVec` (SMT bitvectors, not Int). Overflow becomes a real, checkable error.
- Terms are never built directly. Use smart constructors in `factory.rs` (`and`, `or`, `not`, `ite`, `eq`, `bvadd`, `some_of`, `none_of`, `is_none`, `option_get`, `record_get`, `if_some`, `if_false`, `if_all_some`). They type-check args, constant-fold, and keep terms well-formed.
- `Term: Ord + Eq` and `ArcOrd` (Arc with Ord) make terms hash-consable. The encoder memoizes `terms: HashMap<Term, SmolStr>`, so shared subterms are defined once.

Example of folding in `factory.rs`:

```rust
pub fn ite(t1: Term, t2: Term, t3: Term) -> Term {
    // t1==true || t2==t3 -> t2 ; t1==false -> t3 ; (true,false)->t1 ; (false,true)->not t1 ; ...
}
pub fn if_false(g: Term, t: Term) -> Term { ite(g, none_of(t.type_of()), some_of(t)) }  // "error if g"
pub fn if_some(g: Term, t: Term) -> Term {
    match t.type_of() {
        TermType::Option { ty } => ite(is_none(g), none_of(ty), t),
        _ => if_false(is_none(g), t),
    }
}
```

#### Partiality: every expression compiles to `Option<T>`

None = "evaluation errors". `compile` returns a `Term` of type `Option<T>`.
Doc says the result is "a sound and complete encoding".

```rust
pub fn compile(x: &Expr, env: &SymEnv) -> Result<Term /*Option<T>*/, CompileError> {
  match x.expr_kind() {
    ExprKind::Lit(l) => compile_prim(l, &env.entities),       // some_of(literal)
    ExprKind::Var(v) => compile_var(*v, &env.request),         // some_of(req.principal) ...
    ExprKind::If{test_expr:x1, then_expr:x2, else_expr:x3}
        => compile_if(compile(x1,env)?, compile(x2,env), compile(x3,env)),
    ExprKind::And{left:x1, right:x2} => compile_and(compile(x1,env)?, compile(x2,env)),
    ExprKind::UnaryApp{op,arg} => { let t1 = compile(arg,env)?;
        Ok(if_some(t1.clone(), compile_app1(*op, option_get(t1))?)) }
    ExprKind::BinaryApp{op,arg1,arg2} => { let t1=..; let t2=..;
        Ok(if_some(t1.clone(), if_some(t2.clone(),
             compile_app2(*op, option_get(t1), option_get(t2), &env.entities)?))) }
    ExprKind::GetAttr{expr,attr} => ... if_some(t, compile_get_attr(option_get(t), attr, es)?)
    ...
```

Rules to copy:
- Strict ops: `if_some(a, if_some(b, op(get a, get b)))`. If any arg is None, the result is None.
- Arithmetic checks overflow: `Add` -> `if_false(bvsaddo(a,b), bvadd(a,b))`. Overflow gives None.
- `compile_and`: `if_some(t1, ite(option_get(t1), t2, some_of(false)))`. Left false short-circuits, so a right error is hidden. Same as the interpreter.
- `compile_if`: `if_some(t1, ite(get t1, t2, t3))`.
- `CompileError` (`result.rs`) = `NoSuchEntityType`, `NoSuchAttribute`, `TypeError` (should be unreachable after the validator), `UnsupportedFeature(String)`.
  Unsupported things (empty set literal, `Never`, open records) are rejected with `UnsupportedFeature`. Do the same: fail loudly, never approximate.
- Type dispatch is a match on `(op, t1.type_of(), t2.type_of())`. Every impossible combo falls to `Err(TypeError)`.
- `Eq` on different types: `reducible_eq` returns false when types can never be equal. Otherwise TypeError.

#### Records, entities, options, strings in SMT (`encoder.rs`)

- Option: one declared datatype `(declare-datatype Option (par (X) ((none) (some (val X)))))`. `Term::Some(t)` -> `(some t)`; `None` -> `(as none (Option T))`; `OptionGet` -> `val`.
- Record: a fresh SMT datatype per distinct record type (`record_type_id(n)`), field accessors `record_attr_id`. `RecordGet(attr)` -> accessor call. Optional attrs are typed `Option<T>`.
- Entity: one datatype per entity type. Entity attrs are an uninterpreted fn `Uuf` from entity -> record. `ancestors` (`in`) are one `Uuf` per (type, ancestor type) giving a Set. `SymEntityData { attrs, ancestors, members, tags }`.
- Set: SMT `(Set T)` (cvc5 finite-set theory). `SetMember`, `SetSubset`, `SetInter`.
- String: SMT string theory. `encode_string` escapes non-printable chars as `\u{..}` and `"` as `""`. `like` -> `str.in_re` with a regex built by `encode_pattern`.
- `Bvnego` is rewritten in the encoder to `(= x INT_MIN)` for old cvc5 (documented trusted rewrite).
- Memoized `declare_const` for vars (each `Term::Var` once), `define-fun` for each compound term. The output is a flat let-free ANF-style script: `(define-fun t12 () (Option Bool) (ite ...))`. Linear size, no exponential blowup (there is a regression test `nested_has_chain_encodes_linearly_not_exponentially`).

Z3 note: Cedar targets cvc5 (sets, `bvnego`, Unicode strings). Z3 works for a subset. Stone can avoid sets and Unicode escapes, or use Z3 arrays and `(_ BitVec n)` with Z3-friendly ops (`bvsmul_noovfl` etc.).

#### Script and solver layer (`smtlib_script.rs`, `solver.rs`)

`SmtLibScript` is a trait blanket-implemented for any `AsyncWrite`. Each method writes one line:

```rust
trait SmtLibScript { set_logic, set_option, comment, assert, define_fun, declare_const,
                     declare_fun, declare_datatype, check_sat, get_model, reset, exit }
// impl: emitln(self, &format!("(assert {expr})"))
```

`Solver` trait = `smtlib_input() -> &mut dyn AsyncWrite`, `enable_models()`, `check_sat() -> Decision`, `check_sat_with_model() -> DecisionWithModel`.
`LocalSolver` spawns a child with piped stdin/stdout/stderr and reuses it with `(reset)` between queries:

```rust
Command::new(env CVC5 or "cvc5").args(["--lang","smt"]).args(["--tlimit=60000"])
// from_command(Command::new("z3")...) also supported
enum Decision { Sat, Unsat, Unknown }
```

Reading is line-based on stdout. It checks the child status before each query and maps stderr to `SolverError`. `Unknown` maps to `Error::SolverUnknown`.
Query driver in `symcc.rs`:

```rust
async fn check_unsat_asserts(&mut self, asserts: &Asserts, symenv: &SymEnv) -> Result<bool> {
    if asserts.iter().any(|a| *a == false.into()) { return Ok(true) }   // folded away, no solver
    if asserts.iter().all(|a| *a == true.into())  { return Ok(false) }
    self.emit_reset().await?; set_logic("ALL");
    let mut enc = Encoder::new(symenv, self.solver.smtlib_input())?;
    enc.encode(asserts.iter()).await?;       // declares Option, then defines terms, then (assert id) each
    match self.solver.check_sat().await? { Unsat => Ok(true), Sat => Ok(false), Unknown => Err(SolverUnknown) }
}
```

`check_sat_asserts` also returns a model. `decoder.rs` parses the cvc5 model back to `Interpretation` (concrete request + entities), and in debug builds re-evaluates every assert on it (`assert.interpret(&interp) == true`) to validate the model. Copy that self-check.

#### Verification queries (`verifier.rs`)

Everything is a list of `Asserts` that is UNSAT iff the property holds. A counterexample is a SAT model.

```rust
pub fn verify_evaluate(phi: impl FnOnce(Term)->Term, policy, env) -> Result<Asserts> {
    let term = compile(&policy.condition(), env)?;
    Ok(Arc::new(enforce([&policy_expr], env)      // well-formedness assumptions
        .into_iter().chain([not(phi(term))]).collect()))   // negate the property
}
verify_never_errors(p)      = verify_evaluate(is_some, p, env)
verify_always_matches(p)    = verify_evaluate(|t| eq(t, some_of(true.into())), p, env)
verify_never_matches(p)     = verify_evaluate(|t| not(eq(t, some_of(true.into()))), p, env)
verify_matches_implies(p1,p2) / _equivalent / _disjoint   // pair versions, phi(t1,t2)
// policy-set level (decision terms):
is_authorized(ps, env) = and(permits, not(forbids))      // authorizer.rs
verify_implies(ps1, ps2)       = verify_is_authorized(implies, ...)
verify_always_allows(ps)       = verify_implies(allow_all_pset(), ps)
verify_always_denies(ps)       = verify_implies(ps, empty)
verify_equivalent / verify_disjoint
```

`satisfied_policies` = `any_true(|t| eq(t, some_of(true)), terms)`: a policy "fires" only if its Option<Bool> is `Some(true)`. Errors count as not fired.
`enforcer.rs` adds assumptions that the entity hierarchy is acyclic and transitive.

Mapping to Stone:

| Cedar | Stone |
|---|---|
| `Term` + factory smart ctors | same; copy `Term`, `TermType`, `Op` nearly verbatim |
| `Option<T>` for error | same; "rule applies" = `Some(true)` |
| `SymEnv` (symbolic request + entity fns) | symbolic facts record (one `declare-const` per field) |
| `verify_never_errors` | "rule never overflows / divides by 0 / reads missing" |
| `verify_matches_disjoint(r1,r2)` | rule conflict: SAT means a case where both fire |
| `verify_always_matches`, `verify_always_allows` | gap check: negate "some rule fires" and look for SAT |
| `@check` property | `phi(term)` over the decision term, assert `not(phi)`; SAT gives the counterexample |
| `Decision::Unknown` | report "unknown" (timeout), never "ok" |

Also `symccopt/` is an optimized variant that precompiles policies once (`compiled_policies.rs`) and reuses them across queries. Not needed for v1.

---

## 2. Ruff `crates/ruff_python_parser`

Root: `$RUFF/crates/ruff_python_parser/src`. Token enum is in `$RUFF/crates/ruff_python_ast/src/token.rs`.
Files: `lexer.rs` (2979 lines), `lexer/indentation.rs` (159), `token_source.rs`, `parser/{mod,statement,expression,recovery}.rs`, `error.rs`.

### 2.1 Token kinds

Flat `Copy` enum with no payload. The text comes from the range.

```rust
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum TokenKind {
    Identifier, Int, Float, String, ...,
    Comment,            // filtered before parser
    Newline,            // logical line end
    NonLogicalNewline,  // newline inside (), blank line, comment-only line: filtered
    Indent, Dedent, EndOfFile,
    Lpar, Rpar, Lsqb, Rsqb, Colon, Comma, Semi, Plus, Minus, ...  // one per punct
    // keywords: If, Else, Def, Return, ...
}
```

Lexer API: `next_token() -> TokenKind`, plus `current_range`, `current_flags`. Errors go to `self.errors: Vec<LexicalError>`. A bad char yields `TokenKind::Unknown`.
`TokenSource` (`token_source.rs`) wraps the lexer and skips trivia: `Comment` and `NonLogicalNewline` are dropped there, so the parser never sees them.

### 2.2 INDENT/DEDENT and newlines (core)

Lexer state:

```rust
nesting: u32,                          // depth of ( [ {
indentations: Indentations,            // stack of Indentation
pending_indentation: Option<Indentation>,   // to emit several Dedents one per call
state: State,   // AfterNewline | NonEmptyLogicalLine | AfterEqual | Other
```

`Indentation` has both a column and a character count. Tab = to next multiple of 2 (`TAB_SIZE`). Comparison fails if the two disagree (mixed tabs and spaces):

```rust
pub(super) fn try_compare(self, other: Indentation) -> Result<Ordering, UnexpectedIndentation> {
    let column_ordering = self.column.cmp(&other.column);
    let character_ordering = self.character.cmp(&other.character);
    if column_ordering == character_ordering { Ok(column_ordering) } else { Err(UnexpectedIndentation) }
}
```

Stack:

```rust
pub(super) fn indent(&mut self, indent: Indentation) { self.stack.push(indent); }
pub(super) fn dedent(&mut self) -> Option<Indentation> { self.stack.pop() }
pub(super) fn dedent_one(&mut self, new: Indentation) -> Result<Option<Indentation>, UnexpectedIndentation> {
    let previous = self.dedent();
    match new.try_compare(*self.current())? {
        Less | Equal => Ok(previous),
        Greater => Err(UnexpectedIndentation),   // dedent to a column that was never on the stack
    }
}
```

`lex_token` (top of each token):

```rust
// 1. Emit queued Dedents until stack top == pending indentation
else if let Some(indentation) = self.pending_indentation {
    self.pending_indentation = None;
    match self.indentations.current().try_compare(indentation) {
        Ok(Ordering::Greater) => {
            self.pending_indentation = Some(indentation);
            if self.indentations.dedent_one(indentation).is_err() { return error IndentationError }
            return TokenKind::Dedent;
        }
        Ok(_) => {}  Err(_) => return error
    }
}
// 2. At line start measure leading whitespace; else skip inline whitespace
if self.state.is_after_newline() {
    if let Some(indentation) = self.eat_indentation() { return indentation; }
} else { self.skip_whitespace() }
```

`eat_indentation` counts spaces/tabs (form feed resets). Then:

```rust
// Handle indentation only if this is a new, NOT-all-empty logical line
if !matches!(self.cursor.first(), '\n' | '\r' | '#' | EOF_CHAR) {
    self.state = State::NonEmptyLogicalLine;
    return self.handle_indentation(indentation);
}
None   // blank or comment-only line: no Indent/Dedent
```

`handle_indentation` compares to stack top: `Greater` -> set `pending_indentation`, `dedent_one`, return `Dedent`. `Equal` -> `None`. `Less` -> `indentations.indent(..)`, return `Indent`.

Newline handling inside brackets (just a counter):

```rust
'(' | '[' | '{' => { self.nesting += 1; ... }
')' | ']' | '}' => { self.nesting = self.nesting.saturating_sub(1); ... }
'\n' => return if self.nesting == 0 && !self.state.is_new_logical_line() {
            self.state = State::AfterNewline; TokenKind::Newline
        } else { TokenKind::NonLogicalNewline };   // in parens, or blank line
```

So `Newline` only when depth 0 and the line had tokens. `\` + newline continues a line (handled in `eat_indentation` and the main lexer).
EOF (`consume_end`): unclosed bracket -> error; add a trailing `Newline` if the line had content; then pop one `Dedent` per call until the stack is empty; then `EndOfFile`.

For Stone: ~60 lines of Rust. Use spaces only (reject tabs, simpler), column = indent width, keep `Vec<u32>` stack, `nesting` counter, `pending_dedents` count. Skip the `character` vs `column` check.

### 2.3 Parser

`parser/mod.rs`: `struct Parser { source, tokens: TokenSource, errors: Vec<ParseError>, recovery_context, current_token_id, prev_token_end, ... }`.
Hand-written recursive descent. Errors are collected, never abort. `ParseError { error: ParseErrorType, location: TextRange }`. Result `Parsed<T>` has syntax + errors + tokens. Parsing always returns a tree.

Statements (`parser/statement.rs`). Compound statement body:

```rust
fn parse_body(&mut self, parent_clause: Clause) -> Suite {
    if self.eat(TokenKind::Newline) {
        if self.at(TokenKind::Indent) { return self.parse_block(); }
        self.add_error("Expected an indented block after {parent_clause}", ...);
    } else if self.at_simple_stmt() { return self.parse_simple_statements(); }  // `if x: pass`
    ...
}
fn parse_block(&mut self) -> Suite {
    self.bump(TokenKind::Indent);
    self.parse_list(RecoveryContextKind::BlockStatements, |p| { let s = p.parse_statement(); p.stmt_scratch.push(s); });
    self.expect(TokenKind::Dedent);
    ...
}
```

`parse_if_statement`: `bump(If)`, `parse_named_expression_or_higher`, `expect(Colon)`, `parse_body`, loop `elif` clauses, optional `else`.
`parse_statement` dispatches on `current_token_kind()` (`def`, `if`, `class`, ...) else simple statement.
Helpers: `at(kind)`, `eat(kind) -> bool`, `expect(kind)` (adds an error, does not panic), `bump(kind)` (asserts).

Expressions (`parser/expression.rs`): Pratt parser.
Precedence enum in `$RUFF/crates/ruff_python_ast/src/operator_precedence.rs`, ordered low to high:

```rust
enum OperatorPrecedence { None, Yield, Assign, Starred, Lambda, IfElse, Or, And, Not,
    ComparisonsMembershipIdentity, BitOr, BitXor, BitAnd, LeftRightShift, AddSub,
    MulDivRemain, PosNegBitNot, Exponent, Await }
```

Core loop:

```rust
fn parse_binary_expression_or_higher(&mut self, left_precedence: OperatorPrecedence, ctx) -> ParsedExpr {
    let start = self.node_start();
    let lhs = self.parse_lhs_expression(left_precedence, ctx);       // atom + unary + postfix
    self.parse_binary_expression_or_higher_recursive(lhs, left_precedence, ctx, start)
}
loop {
    let Some(operator) = BinaryLikeOperator::try_from_tokens(current_token, next_token) else { break };
    let new_precedence = operator.precedence();
    let stop = if new_precedence.is_right_associative() { new_precedence < left_precedence }
               else { new_precedence <= left_precedence };
    if stop { break; }
    left = match operator {
        Boolean(op)    => parse_boolean_expression(...),      // flattens a or b or c
        Comparison(op) => parse_comparison_expression(...),   // chains a < b < c
        Binary(op)     => { self.bump(TokenKind::from(op));
                            let right = self.parse_binary_expression_or_higher(new_precedence, ctx);
                            BinOp{left, op, right} }
    };
}
```

Two-token lookahead via `self.peek()` for `is not` and `not in`.

Error recovery (`parse_list` + `RecoveryContext`): each list kind knows its "element start" and "terminator" tokens:

```rust
loop {
    if 0 < unexpected_indents && self.at(Dedent) { unexpected_indents -= 1; self.bump(Dedent); }
    else if kind.is_list_element(self)           { parse_element(self); }
    else if kind.is_regular_list_terminator(self){ break; }
    else {
        if self.is_enclosing_list_element_or_terminator() { self.tokens.re_lex_logical_token(); break; }
        self.add_error(kind.create_error(self), self.current_token_range());
        if matches!(kind, ModuleStatements | BlockStatements) && self.at(Indent) { unexpected_indents += 1; }
        self.bump_any();    // skip one token, always makes progress
    }
}
```

Other guards: `ParserProgress::assert_progressing` (panic if the token id did not move: no infinite loops). `with_recursion` (depth limit). Missing pieces become `Expr::Invalid` nodes with the error recorded.
`re_lex_logical_token` re-lexes after an error inside brackets: a `)` missing means the lexer thinks it is still in parens, so recovery resets `nesting` and re-lexes the newline as a real `Newline`. Skip for v1.

For Stone:
- Copy: flat `TokenKind`, trivia filtering in a token source, `at/eat/expect/bump`, `parse_body`/`parse_block`, Pratt loop with `precedence()` and associativity, error vector, "always return a tree".
- Skip: f-strings, soft keywords, IPython, re-lexing, scratch buffers.

---

## 3. Mojo (5 bullets)

- The Mojo compiler is open source since August 2026 (`$MOD/README.md`: "Mojo compiler: /Mojo (since August 2026)"). The stdlib has been open since March 2024. Compiler source is C++/MLIR in `$MOD/Mojo/lib/` (`MojoParser/Lexer.cpp`, `ParserStmts.cpp`, `ParserExprs.cpp`, `LITDialect`, `Elaborator`). It is large and tied to MLIR, so it is poor material to copy for a small Rust front end. Use it only to check syntax and semantics.
- `def` vs `fn` was retired by an accepted proposal (`$MOD/Mojo/proposals/fn-to-def-migration.md`, 23 Feb 2026): `fn` goes away, `def` becomes non-raising, `def raises` is the raising form. Stdlib already uses `def` everywhere (for example `$MOD/Mojo/stdlib/std/collections/optional.mojo`: `def __init__(out self)`). For Stone: one keyword `def`, and effects/partiality are marked explicitly in the signature.
- `struct` is a nominal value type with generic params in square brackets and trait list in parens: `struct Optional[T: AnyType](...)`, `struct EmptyOptionalError[T: AnyType](...)`. Methods are plain `def` inside. Copy: `[T: Trait]` generics, structs for records.
- `var` declares a mutable binding with a scope: `var a = Optional(1)`, `var b = Optional[Int](None)`. Design doc: `$MOD/Mojo/proposals/variable-bindings.md` (Python has no declarations or block scopes; Mojo adds them). Stone laws are mostly pure, so it can skip `var` and keep immutable `x = expr` or `let`.
- Argument conventions are written before the name: `out self`, `mut writer`, and `raises` after the parameter list (`def foo(x: Int) raises -> Int`). Typed raises is also proposed (`proposals/typed-raises.md`). Useful idea for Stone: show partiality in the type or signature (for example `def f(x: int) -> int` can fail on overflow, checked by SMT with `@check`).

---

## 4. Concrete adoption plan for Stone

1. Lexer: hand-written, ruff style (`nesting`, indent stack, pending dedents, `Newline` vs `NonLogicalNewline`, EOF flush). Flat `TokenKind`. Spans are byte ranges.
2. Parser: recursive descent + Pratt for expressions, `Parser { tokens, errors }`, `expect()` pushes an error, `parse_list` with recovery contexts for block statements. Return `(Module, Vec<ParseError>)`.
3. AST: single `ExprKind` enum with `Arc`/`Box` children, a span and a type slot (Cedar `Expr<T>`). `and`/`or`/`if` are their own variants.
4. Type check: `fn check(&self, e, errors: &mut Vec<TypeError>) -> Typed` with a recovery type on failure. Errors are structs with a span. Add flow-sensitive "known present" facts (Cedar capabilities) only if Stone has optional values.
5. Core IR + concrete interpreter: `Result<Value, EvalError>` with exact short-circuit. Stamp spans in one wrapper.
6. SymCC: copy Cedar's `Term`, `TermType`, `Op`, factory smart constructors, and the `compile(expr, env) -> Term<Option<T>>` shape. Use 64-bit `BitVec` for ints with `bvs{add,sub,mul}o` overflow guards. Write the `Encoder` (memoized `define-fun` per term) and a `Solver` that spawns `z3 -in` with piped stdio, reads `sat|unsat|unknown`, then `get-model`.
7. Queries: `Asserts` = assumptions + `not(property)`. Unsat means holds. Conflict = `and(fires(r1), fires(r2))` sat. Gap = `not(or(fires...))` sat. `@check` = `not(phi(decision))` sat. Fold `true`/`false` asserts before calling Z3. Treat `unknown` as its own result. Re-evaluate the model with the concrete interpreter as a self-check (differential test: interpreter vs. Z3 model).
8. Error types: `thiserror` + `miette::Diagnostic`, one enum per phase, each carries a span.

Fragile or unverified:
- Cedar notes cvc5 is the "officially supported" solver. I did not run Z3 on its output. Sets, `str.in_re` and `bvnego` may need Z3 equivalents (the encoder already rewrites `bvnego`).
- I did not read `decoder.rs` (model parsing) or `symccopt/` in detail.
- Ruff line numbers and quotes are from main as of today; ruff changes often.
