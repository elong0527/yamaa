/-
Finite binary64 numbers as exact integers.

Every finite binary64 number is an integer multiple of 2^-1074, the least
subnormal, so this model writes one as the integer count of those units.
An `int` is then `i * scale` units, and every comparison VALUE-19 asks for
becomes a comparison of two integers, with no rounding anywhere.
-/

namespace Formal

/-- The number of units in 1: every finite binary64 is `units / scale`. -/
def scale : Int := Int.ofNat (2 ^ 1074)

theorem scale_pos : 0 < scale := Int.ofNat_lt.mpr (Nat.two_pow_pos 1074)

theorem scale_eq : scale = 2 ^ 1074 := Int.natCast_pow 2 1074

/-- The units of the binary64 number with these 64 bits (IEEE 754-2019,
3.4), or none for an infinity or a NaN. A subnormal significand counts
units directly; a normal one, with its implicit leading bit, is shifted
by its biased exponent less one. -/
def Binary64.units (bits : Nat) : Option Int :=
  let sign := bits / 2 ^ 63 % 2
  let exponent := bits / 2 ^ 52 % 2 ^ 11
  let fraction := bits % 2 ^ 52
  if exponent = 2047 then none
  else
    let magnitude : Nat :=
      if exponent = 0 then fraction else (fraction + 2 ^ 52) * 2 ^ (exponent - 1)
    some (if sign = 1 then -(magnitude : Int) else magnitude)

-- The decoding reads the units the standard gives these encodings.
example : Binary64.units 0x3FF0000000000000 = some scale := by decide +kernel
example : Binary64.units 0x0000000000000001 = some 1 := by decide +kernel
example : Binary64.units 0x8000000000000000 = some 0 := by decide +kernel
example : Binary64.units 0x7FF0000000000000 = none := by decide +kernel
-- 2^53 = 9007199254740992.0, the float of VALUE-19's example.
example : Binary64.units 0x4340000000000000 = some (2 ^ 53 * scale) := by decide +kernel

/-- An `i64`, the range VALUE-5 gives an `int`. -/
def InI64 (i : Int) : Prop := -2 ^ 63 <= i /\ i < 2 ^ 63

/-- An integer that a binary64 holds exactly: a significand below `2^53`
times a power of two (IEEE 754-2019, 3.3). Every exponent an `i64`-sized
integer needs is inside binary64's range, so none is bounded here. -/
def Representable (t : Int) : Prop :=
  Exists fun (m : Int) => Exists fun (e : Nat) => m.natAbs < 2 ^ 53 /\ t = m * 2 ^ e

theorem representable_of_small {t : Int} (h : t.natAbs < 2 ^ 53) : Representable t :=
  ⟨t, 0, h, by rw [Int.pow_zero, Int.mul_one]⟩

theorem representable_neg {t : Int} (h : Representable t) : Representable (-t) := by
  obtain ⟨m, e, hm, rfl⟩ := h
  exact ⟨-m, e, by rw [Int.natAbs_neg]; exact hm, by rw [Int.neg_mul]⟩

/-- A normal magnitude `M * 2^k` keeps a significand below `2^53` when
truncated to an integer: either it is already one, or truncation leaves at
most `M`. -/
theorem normal_representable {M : Nat} (k : Nat) (hM : M < 2 ^ 53) :
    Representable ((((M * 2 ^ k : Nat) : Int)).tdiv scale) := by
  push_cast; rw [scale_eq]
  by_cases hk : 1074 <= k
  . have split : (2 : Int) ^ k = 2 ^ (k - 1074) * 2 ^ 1074 := by
      rw [<- Int.pow_add, Nat.sub_add_cancel hk]
    rw [split, <- Int.mul_assoc, Int.mul_tdiv_cancel _ (Int.ne_of_gt (Int.pow_pos (by decide)))]
    exact ⟨M, k - 1074, by simpa using hM, rfl⟩
  . have split : (2 : Int) ^ 1074 = 2 ^ k * 2 ^ (1074 - k) := by
      rw [<- Int.pow_add, Nat.add_sub_cancel' (by omega)]
    rw [split, Int.mul_comm (M : Int), Int.mul_tdiv_mul_of_pos _ _ (Int.pow_pos (by decide))]
    apply representable_of_small
    exact Nat.lt_of_le_of_lt (Int.natAbs_tdiv_le_natAbs _ _) (by simpa using hM)

/-- The integral part of a finite binary64 is a binary64 (IEEE 754-2019,
5.3.1, roundToIntegralTowardZero is exact), so converting it back from an
integer loses nothing. -/
theorem integral_representable {bits : Nat} {u : Int} (h : Binary64.units bits = some u) :
    Representable (u.tdiv scale) := by
  unfold Binary64.units at h
  have hf : bits % 2 ^ 52 < 2 ^ 52 := Nat.mod_lt _ (Nat.two_pow_pos 52)
  generalize bits % 2 ^ 52 = f at h hf
  generalize bits / 2 ^ 52 % 2 ^ 11 = e at h
  generalize bits / 2 ^ 63 % 2 = s at h
  simp only at h
  split at h
  . cases h
  . injection h with h
    subst h
    have magnitude : Representable
        (((if e = 0 then f else (f + 2 ^ 52) * 2 ^ (e - 1) : Nat) : Int).tdiv scale) := by
      split
      . apply representable_of_small
        exact Nat.lt_of_le_of_lt (Int.natAbs_tdiv_le_natAbs _ _) (by simp; omega)
      . exact normal_representable (e - 1) (by omega)
    split
    . rw [Int.neg_tdiv]; exact representable_neg magnitude
    . exact magnitude

end Formal
