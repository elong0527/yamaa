# Formal proofs

Machine-checked proofs, in [Lean 4](https://lean-lang.org), that parts of the
Rust engine meet their rule cards. This is a pilot of one rule:
[VALUE-19](../rules/values.md#value-19), "an int and a float compare exactly".

Tests and fuzzing check the inputs someone thought of or the fuzzer found. A
proof covers every input: here, all 2^64 `i64` values against every finite
binary64.

## Why VALUE-19

`rust/crates/yamaa-core` decides VALUE-19 in two places that must agree:

- `compare_int_float` (`src/value.rs`), the order behind predicates,
  `greatest`, `least`, `MIN`, `MAX` and every order term;
- `Key::matching` (`src/table_grouping.rs`), the key equality behind lookup
  key pairs and an intermediate's `unique` check.

Both have boundary cases at 2^53 and 2^63 that are easy to get wrong and hard
to sample. A proof that each one equals the rule also proves the two agree.

## What is proved

| Theorem | Claim |
| --- | --- |
| `compareIntFloat_exact` | `compare_int_float` returns the exact comparison for every `i64` and every finite binary64. |
| `compareNumeric_exact`, `compareNumeric_swap`, `compareNumeric_le_trans`, `compareNumeric_eq_trans` | `compare_numeric` is a total preorder by exact value. That is what VALUE-22 and VALUE-23 rely on for a determined row order, and what Rust's `sort_by` requires: it may panic when the comparator is not a total order. |
| `keyMatching_iff_compare` | `Key::matching` gives an `i64` and a finite float the same key exactly when `compare_int_float` finds them equal. |
| `integral_representable` | The integral part of a finite binary64 is itself a binary64, so the `integral as f64` and `number.trunc()` steps are exact. |

`Formal/Binary64.lean` decodes the 64 bits of a binary64 to an exact integer
count of 2^-1074 units, so every comparison becomes an integer comparison.
`Formal/Value19.lean` transcribes the Rust, quotes each excerpt it reads, and
proves the theorems.

## What is trusted

- The Lean kernel and its three standard axioms (`propext`, `Classical.choice`,
  `Quot.sound`). The proofs use no `sorry`, no `native_decide` and no Mathlib.
- The Rust primitives, as IEEE 754 and the Rust reference define them:
  comparing two binary64 values is exact; `f as i64` truncates toward zero and
  saturates. Of `i as f64`, only its exactness on an integer that binary64
  holds exactly is assumed, so the proofs hold however other integers round.
- The transcription. `check_transcriptions.py` fails when a quoted excerpt is
  no longer in its Rust source, so a change to that code has to be reread
  against the model. A reviewer still reads each excerpt against its Lean
  definition.

Not covered: float-to-float key equality. It rests on binary64 having one
encoding per nonzero finite value, which is not proved here. The `ValueRef`
dispatch around `compare_numeric` is not covered either.

## Running

Install the release that `lean-toolchain` names, through
[elan](https://github.com/leanprover/elan) or from its release archive, then,
from `formal/`:

```bash
lake build
```

From the repository root:

```bash
python3 formal/check_transcriptions.py
```

The `Formal` workflow runs both whenever `formal/` or the transcribed Rust
changes. It is not a required check.

## Adding a proof

Pick a rule whose claim is a property of a pure function. Quote the Rust it
models in the definition's docstring, together with the source's path from the
repository root. State the theorem in the rule card's terms.
