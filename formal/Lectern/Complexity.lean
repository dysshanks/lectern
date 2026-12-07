/-
  Cost bounds under an explicit, countable model.

  These are operation counts, not timings. That distinction is the whole point: Lean can
  prove comparisons; only a benchmark can prove microseconds (docs/formal-verification.md).
-/

import Lectern.Basic

namespace Lectern

/-- Comparisons performed by a linear scan for `target`. -/
def linearComparisons (target : Nat) : List Nat → Nat
  | [] => 0
  | x :: xs => if x == target then 1 else 1 + linearComparisons target xs

theorem linearComparisons_le_length (target : Nat) (l : List Nat) :
    linearComparisons target l ≤ l.length := by
  induction l with
  | nil => simp [linearComparisons]
  | cons x xs ih =>
      unfold linearComparisons
      split
      · simp
      · simp
        omega

end Lectern
