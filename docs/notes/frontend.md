# Frontend notes (lexer + parser)

No change to `ast.rs` was needed. Spec clarifications the parser implements, proposed for `docs/spec.md`:

## 1. `match`, `case`, `rule`, `beats` are soft keywords

The spec lists them as keywords, but its own amendment example uses `case` as a parameter
(`def cares_limit(case: Case)`, `case.filed`). Like Python's `match`/`case`, the parser treats them
as names wherever a name fits:

```python
def limit(case: Case) -> Money:     # parameter
    rule = case.rule(beats=1)       # local, attribute, keyword argument
    match case:                     # statement: `match` not followed by `=`
        case case:                  # `case` keyword, then a name pattern
            return case
```

A statement that starts with `rule` or `match` is a rule or match statement unless the next token is `=`.
Proposed spec line for section 1: "`match case rule beats` are soft keywords: they can also be used as names."

## 2. Small syntax additions (Python-compatible)

- One simple statement after `:` on the same line: `if x: return 1`, `case _: return $0`.
- Adjacent string literals concatenate: `rule "84.1" " (a)":`, useful for long quotes.
- Docstrings and rule quotes are cleaned like `inspect.cleandoc` (common indentation removed).
- Trailing commas in parameter lists, argument lists, lists, type arguments and `import (x, y,)`.

## 3. Known gaps

- `a == not b` and `a + not b` are accepted (Python rejects them); the tree is unambiguous.
- Nesting deeper than 64 (blocks, parentheses, unary chains, type arguments) is a syntax error.
- Unclosed bracket recovery is a heuristic: a newline inside brackets ends the logical line only when
  the next line starts with `def class from import return assert assume pass elif`.
