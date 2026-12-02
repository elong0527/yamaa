import Formal.Binary64

/-
VALUE-19: an int and a float compare exactly.

The rule card (`rules/values.md#value-19`) asks that every comparison of
a mixed `int` and `float` pair use its exact value, "never rounding the
integer to binary64": predicates, extremes, order terms and lookup keys
alike. `rust/crates/yamaa-core` holds two judgements of that one rule:

* `compare_int_float` in `src/value.rs`, the order every predicate,
  extreme, `MIN`, `MAX` and order term uses (through `compare_numeric`);
* `Key::matching` in `src/table_grouping.rs`, the key equality of lookup
  key pairs and an intermediate's `unique` check (LOOKUP-9).

Each is transcribed below, statement by statement, and proved equal to the
rule for every `i64` and every finite binary64. The two judgements
therefore agree with each other on all 2^64 x 2^64 mixed pairs, not on a
sample of them.

The Rust primitives are modelled by what IEEE 754 and the Rust reference
fix, and nothing more:

* comparing two binary64 values is exact;
* `f as i64` truncates toward zero and saturates at the `i64` bounds
  (`asI64`);
* `i as f64` rounds to nearest. Only its exactness on an integer that
  binary64 holds exactly (`Representable`) is assumed, as
  `ExactOnRepresentable`: the proofs hold for every rounding with that
  property, so they never depend on how any other integer would round.
-/

namespace Formal

/-! ## The rule -/

/-- VALUE-19: an `int` and a float, the latter in units, compared by their
exact mathematical values. -/
def exact (integer float : Int) : Ordering := compare (integer * scale) float

/-! ## The Rust primitives -/

/-- `float as i64` for a finite float, in units: truncation toward zero,
saturating at the `i64` bounds. -/
def asI64 (float : Int) : Int :=
  if float.tdiv scale < -2 ^ 63 then -2 ^ 63
  else if 2 ^ 63 - 1 < float.tdiv scale then 2 ^ 63 - 1
  else float.tdiv scale

/-- What IEEE 754 fixes of `integer as f64`, a float in units: an integer
that binary64 holds exactly converts to itself. -/
def ExactOnRepresentable (toF64 : Int -> Int) : Prop :=
  forall t, Representable t -> toF64 t = t * scale

/-! ## Truncation -/

/-- Truncation leaves less than one unit of `d` either way. -/
theorem tdiv_near {n d : Int} (hd : 0 < d) :
    n.tdiv d * d - d < n /\ n < n.tdiv d * d + d := by
  have h := Int.tmod_add_tdiv_mul n d
  have h1 := Int.tmod_lt_of_pos n hd
  have h2 := Int.lt_tmod_of_pos n hd
  omega

/-- Truncation never moves away from zero. -/
theorem tdiv_toward_zero (n d : Int) :
    (0 <= n -> n.tdiv d * d <= n) /\ (n < 0 -> n <= n.tdiv d * d) := by
  have h := Int.tmod_add_tdiv_mul n d
  constructor
  . intro hn
    have := Int.tmod_nonneg d hn
    omega
  . intro hn
    have := Int.tmod_nonneg d (Int.neg_nonneg_of_nonpos (Int.le_of_lt hn))
    rw [Int.neg_tmod] at this
    omega

/-- A float in `[-2^63, 2^63)` truncates into the `i64` range. -/
theorem integral_in_i64 {float : Int}
    (lt : float < 2 ^ 63 * scale) (ge : -2 ^ 63 * scale <= float) :
    InI64 (float.tdiv scale) := by
  have hs := scale_pos
  obtain ⟨below, above⟩ := tdiv_near (n := float) hs
  obtain ⟨nonneg, neg⟩ := tdiv_toward_zero float scale
  generalize float.tdiv scale = t at *
  by_cases hf : 0 <= float
  . -- 0 <= t, from float < (t + 1) * scale, and t * scale <= float.
    have h1 : 0 * scale < (t + 1) * scale := by rw [Int.add_mul]; omega
    have h2 : t * scale < 2 ^ 63 * scale := by have := nonneg hf; omega
    have := (Int.mul_lt_mul_right hs).mp h1
    have := (Int.mul_lt_mul_right hs).mp h2
    exact ⟨by omega, by omega⟩
  . -- t <= 0, from (t - 1) * scale < float, and float <= t * scale.
    have h1 : (t - 1) * scale < 0 * scale := by rw [Int.sub_mul]; omega
    have h2 : -2 ^ 63 * scale <= t * scale := by have := neg (by omega); omega
    have := (Int.mul_lt_mul_right hs).mp h1
    have := (Int.mul_le_mul_right hs).mp h2
    exact ⟨by omega, by omega⟩

/-- On a float in `[-2^63, 2^63)` the saturating cast is the truncation. -/
theorem asI64_of_in_range {float : Int}
    (lt : float < 2 ^ 63 * scale) (ge : -2 ^ 63 * scale <= float) :
    asI64 float = float.tdiv scale := by
  have := integral_in_i64 lt ge
  unfold asI64 InI64 at *
  split
  . omega
  . split
    . omega
    . rfl

/-! ## `compare_int_float` -/

section
variable (toF64 : Int -> Int)

/-- `compare_int_float` of `rust/crates/yamaa-core/src/value.rs`, statement
by statement:

```rust
if float >= UPPER_EXCLUSIVE { return Ordering::Less; }
if float < LOWER { return Ordering::Greater; }
let integral = float as i64;
match integer.cmp(&integral) {
    Ordering::Equal => compare_floats(integral as f64, float),
    order => order,
}
``` -/
def compareIntFloat (integer float : Int) : Ordering :=
  if float >= 2 ^ 63 * scale then .lt
  else if float < -2 ^ 63 * scale then .gt
  else
    let integral := asI64 float
    match compare integer integral with
    | .eq => compare (toF64 integral) float
    | order => order

/-- The heart of the algorithm, for any positive unit `d`: comparing an
integer with the truncation first, then the truncation with the value,
gives the exact comparison. Any integer within one unit of the value
would do; truncation is one. -/
theorem compare_via_integral (i n : Int) {d : Int} (hd : 0 < d) :
    (match compare i (n.tdiv d) with
     | .eq => compare (n.tdiv d * d) n
     | order => order) = compare (i * d) n := by
  obtain ⟨below, above⟩ := tdiv_near (n := n) hd
  generalize n.tdiv d = t at below above
  rcases Int.lt_trichotomy i t with h | h | h
  . have hm : i * d <= (t - 1) * d := (Int.mul_le_mul_right hd).mpr (by omega)
    rw [Int.sub_mul, Int.one_mul] at hm
    have ho : compare (i * d) n = .lt := Int.compare_eq_lt.mpr (by omega)
    simp only [Int.compare_eq_lt.mpr h, ho]
  . subst h
    simp only [Int.compare_eq_eq.mpr rfl]
  . have hm : (t + 1) * d <= i * d := (Int.mul_le_mul_right hd).mpr (by omega)
    rw [Int.add_mul, Int.one_mul] at hm
    have ho : compare (i * d) n = .gt := Int.compare_eq_gt.mpr (by omega)
    simp only [Int.compare_eq_gt.mpr h, ho]

variable {toF64}

/-- `compare_int_float` is VALUE-19's comparison for every `i64` and every
finite binary64. -/
theorem compareIntFloat_exact (hf : ExactOnRepresentable toF64)
    {integer float : Int} {bits : Nat}
    (hi : InI64 integer) (hb : Binary64.units bits = some float) :
    compareIntFloat toF64 integer float = exact integer float := by
  have hs := scale_pos
  unfold compareIntFloat exact InI64 at *
  obtain ⟨lo, hi⟩ := hi
  have upper : integer * scale < 2 ^ 63 * scale := (Int.mul_lt_mul_right hs).mpr hi
  have lower : -2 ^ 63 * scale <= integer * scale := (Int.mul_le_mul_right hs).mpr lo
  split
  . exact (Int.compare_eq_lt.mpr (by omega)).symm
  . split
    . exact (Int.compare_eq_gt.mpr (by omega)).symm
    . rename_i ge lt
      rw [asI64_of_in_range (by omega) (by omega)]
      simp only [hf _ (integral_representable hb)]
      exact compare_via_integral integer float hs

end

/-! ## `compare_numeric`: an order a sort can use -/

/-- A present number as `compare_numeric` receives it: an `i64`, or a
finite float in units. -/
inductive Numeric where
  | int (value : Int)
  | float (units : Int)

/-- The exact value of a number, in units. -/
def Numeric.units : Numeric -> Int
  | .int value => value * scale
  | .float units => units

/-- An `int` holds an `i64`, and a float the units of a finite binary64. -/
def Numeric.Valid : Numeric -> Prop
  | .int value => InI64 value
  | .float units => Exists fun bits => Binary64.units bits = some units

/-- `compare_numeric` of `rust/crates/yamaa-core/src/value.rs`:

```rust
match (left, right) {
    (Numeric::Int(a), Numeric::Int(b)) => a.cmp(&b),
    (Numeric::Int(a), Numeric::Float(b)) => compare_int_float(a, b),
    (Numeric::Float(a), Numeric::Int(b)) => compare_int_float(b, a).reverse(),
    (Numeric::Float(a), Numeric::Float(b)) => compare_floats(a, b),
}
```

`compare_floats` orders two finite floats as IEEE 754 compares them, by
value with both zeros equal, which is how their unit counts compare:

```rust
if left < right {
    Ordering::Less
} else if left > right {
    Ordering::Greater
} else {
    Ordering::Equal
}
``` -/
def compareNumeric (toF64 : Int -> Int) : Numeric -> Numeric -> Ordering
  | .int a, .int b => compare a b
  | .int a, .float b => compareIntFloat toF64 a b
  | .float a, .int b => (compareIntFloat toF64 b a).swap
  | .float a, .float b => compare a b

section
variable {toF64 : Int -> Int} (hf : ExactOnRepresentable toF64)
include hf

/-- `compare_numeric` orders every pair of valid numbers by exact value. -/
theorem compareNumeric_exact {a b : Numeric} (ha : a.Valid) (hb : b.Valid) :
    compareNumeric toF64 a b = compare a.units b.units := by
  have hs := scale_pos
  cases a <;> cases b <;> simp only [compareNumeric, Numeric.units, Numeric.Valid] at *
  . rename_i x y
    rcases Int.lt_trichotomy x y with h | h | h
    . rw [Int.compare_eq_lt.mpr h, Int.compare_eq_lt.mpr ((Int.mul_lt_mul_right hs).mpr h)]
    . subst h; rw [Int.compare_eq_eq.mpr rfl, Int.compare_eq_eq.mpr rfl]
    . rw [Int.compare_eq_gt.mpr h, Int.compare_eq_gt.mpr ((Int.mul_lt_mul_right hs).mpr h)]
  . obtain ⟨bits, hb⟩ := hb
    exact compareIntFloat_exact hf ha hb
  . obtain ⟨bits, ha⟩ := ha
    rw [compareIntFloat_exact hf hb ha, exact, Int.compare_swap]

/-- Swapping the operands swaps the order. -/
theorem compareNumeric_swap {a b : Numeric} (ha : a.Valid) (hb : b.Valid) :
    (compareNumeric toF64 a b).swap = compareNumeric toF64 b a := by
  rw [compareNumeric_exact hf ha hb, compareNumeric_exact hf hb ha, Int.compare_swap]

/-- Not greater is transitive. -/
theorem compareNumeric_le_trans {a b c : Numeric}
    (ha : a.Valid) (hb : b.Valid) (hc : c.Valid)
    (hab : compareNumeric toF64 a b != .gt) (hbc : compareNumeric toF64 b c != .gt) :
    compareNumeric toF64 a c != .gt := by
  rw [compareNumeric_exact hf ha hb] at hab
  rw [compareNumeric_exact hf hb hc] at hbc
  rw [compareNumeric_exact hf ha hc]
  simp only [bne_iff_ne, ne_eq, Int.compare_ne_gt] at *
  exact Int.le_trans hab hbc

/-- Equality is transitive, so ties form classes and VALUE-23's
construction order breaks them one way. -/
theorem compareNumeric_eq_trans {a b c : Numeric}
    (ha : a.Valid) (hb : b.Valid) (hc : c.Valid)
    (hab : compareNumeric toF64 a b = .eq) (hbc : compareNumeric toF64 b c = .eq) :
    compareNumeric toF64 a c = .eq := by
  rw [compareNumeric_exact hf ha hb, Int.compare_eq_eq] at hab
  rw [compareNumeric_exact hf hb hc, Int.compare_eq_eq] at hbc
  rw [compareNumeric_exact hf ha hc, Int.compare_eq_eq]
  exact hab.trans hbc

end

/-! ## `Key::matching` -/

/-- A key as `Key::matching` builds one for a number. A float key holds
the float's bits, with both zeros made one; a finite binary64 has one
encoding per nonzero value, so the float's units stand for its bits. -/
inductive Key where
  | int (value : Int)
  | float (units : Int)
  deriving DecidableEq

/-- `Key::matching` of `rust/crates/yamaa-core/src/table_grouping.rs`,
statement by statement:

```rust
if let ValueRef::Float(number) = value {
    let number = number.get();
    if number == number.trunc()
        && (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&number)
    {
        return Self::Int(number as i64);
    }
}
Self::from(value)
```

`number.trunc()` is exact, as `integral_representable` proves, so the first
test compares the float with its truncation exactly. `Self::from` keeps an
`int` as its `Int` key and any other float as its `Float` key. -/
def keyMatching : Numeric -> Key
  | .int value => .int value
  | .float units =>
    if units.tdiv scale * scale = units /\
        -2 ^ 63 * scale <= units /\ units < 2 ^ 63 * scale
    then .int (asI64 units)
    else .float units

/-- Key matching and the order agree on every mixed pair: an `i64` and a
finite float get one key exactly when `compare_int_float` finds them
equal. So a lookup by key and a predicate by comparison never disagree
about which `int` a float equals. -/
theorem keyMatching_iff_compare {toF64 : Int -> Int} (hf : ExactOnRepresentable toF64)
    {integer float : Int} {bits : Nat}
    (hi : InI64 integer) (hb : Binary64.units bits = some float) :
    keyMatching (.int integer) = keyMatching (.float float) <->
      compareIntFloat toF64 integer float = .eq := by
  have hs := scale_pos
  rw [compareIntFloat_exact hf hi hb, exact, Int.compare_eq_eq]
  simp only [keyMatching]
  obtain ⟨lo, hi⟩ := hi
  constructor
  . intro h
    split at h
    . rename_i hc
      obtain ⟨integral, ge, lt⟩ := hc
      injection h with h
      rw [h, asI64_of_in_range lt ge]; exact integral
    . cases h
  . intro h
    have ht : float.tdiv scale = integer := by
      rw [<- h]; exact Int.mul_tdiv_cancel integer (Int.ne_of_gt hs)
    have inside : float.tdiv scale * scale = float /\
        -2 ^ 63 * scale <= float /\ float < 2 ^ 63 * scale := by
      refine ⟨by rw [ht, h], ?_, ?_⟩
      . rw [<- h]; exact (Int.mul_le_mul_right hs).mpr lo
      . rw [<- h]; exact (Int.mul_lt_mul_right hs).mpr hi
    split
    . rw [asI64_of_in_range inside.2.2 inside.2.1, ht]
    . rename_i outside; exact absurd inside outside

/-! ## The rule card's example -/

-- `9007199254740993` and `9007199254740992.0` (bits 0x4340000000000000)
-- are unequal everywhere: the order puts the int above the float, and key
-- matching gives them different keys.
example : exact 9007199254740993 (2 ^ 53 * scale) = .gt := by decide +kernel
example : keyMatching (.int 9007199254740993) != keyMatching (.float (2 ^ 53 * scale)) := by
  decide +kernel

end Formal
