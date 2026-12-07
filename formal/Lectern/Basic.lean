/-
  Shared vocabulary for the Lectern proofs.

  The model is intentionally small: an ordered entry, a filter, a bounded prefix, and the
  membership lemmas every later module needs. Nothing here depends on Mathlib, so the
  proofs stay fast to build and honest about what they assume.

  `select` matches on `Bool` instead of using `if`, and every proof splits on the concrete
  `p x = true` / `p x = false` equation, so reduction never depends on `Decidable`
  normalisation.
-/

namespace Lectern

/-- A catalogue entry as the pagination model sees it: a sort key and a tie-breaking id. -/
structure Entry where
  key : Nat
  id : Nat
deriving Repr, DecidableEq

/-- Strict keyset order on `(key, id)`. -/
def Entry.lt (a b : Entry) : Bool :=
  decide (a.key < b.key) || (a.key == b.key && decide (a.id < b.id))

/-- Keep the elements satisfying `p`, preserving order. -/
def select (p : α → Bool) : List α → List α
  | [] => []
  | x :: xs =>
      match p x with
      | true => x :: select p xs
      | false => select p xs

/-- The first `n` elements. -/
def takeN : Nat → List α → List α
  | 0, _ => []
  | _ + 1, [] => []
  | n + 1, x :: xs => x :: takeN n xs

theorem takeN_length_le (n : Nat) (l : List α) : (takeN n l).length ≤ n := by
  induction n generalizing l with
  | zero => simp [takeN]
  | succ n ih =>
      cases l with
      | nil => simp [takeN]
      | cons x xs =>
          simp [takeN]
          exact ih xs

theorem select_length_le (p : α → Bool) (l : List α) : (select p l).length ≤ l.length := by
  induction l with
  | nil => simp [select]
  | cons x xs ih =>
      cases hp : p x with
      | true => simp [select, hp, List.length_cons]; omega
      | false => simp [select, hp, List.length_cons]; omega

/-- Filtering never introduces an element. -/
theorem mem_select {p : α → Bool} {x : α} {l : List α} (h : x ∈ select p l) : x ∈ l := by
  induction l with
  | nil => simp [select] at h
  | cons y ys ih =>
      cases hp : p y with
      | true =>
          simp only [select, hp, List.mem_cons] at h
          rcases h with hxy | htail
          · subst hxy
            exact List.mem_cons_self ..
          · exact List.mem_cons_of_mem _ (ih htail)
      | false =>
          simp only [select, hp] at h
          exact List.mem_cons_of_mem _ (ih h)

/-- Every element of a filtered list satisfies the predicate. -/
theorem select_mem_sound {p : α → Bool} {x : α} {l : List α}
    (h : x ∈ select p l) : p x = true := by
  induction l with
  | nil => simp [select] at h
  | cons y ys ih =>
      cases hp : p y with
      | true =>
          simp only [select, hp, List.mem_cons] at h
          rcases h with hxy | htail
          · subst hxy
            exact hp
          · exact ih htail
      | false =>
          simp only [select, hp] at h
          exact ih h

/-- An element satisfying the predicate survives the filter. -/
theorem mem_select_of_mem {p : α → Bool} {x : α} {l : List α}
    (hmem : x ∈ l) (hpx : p x = true) : x ∈ select p l := by
  induction l with
  | nil => simp at hmem
  | cons y ys ih =>
      cases hpy : p y with
      | true =>
          simp only [select, hpy, List.mem_cons] at hmem ⊢
          rcases hmem with hxy | htail
          · subst hxy
            exact Or.inl rfl
          · exact Or.inr (ih htail)
      | false =>
          simp only [select, hpy, List.mem_cons] at hmem ⊢
          rcases hmem with hxy | htail
          · subst hxy
            rw [hpx] at hpy
            cases hpy
          · exact ih htail

/-- A bounded prefix only contains elements of the original list. -/
theorem takeN_mem {x : α} {n : Nat} {l : List α} (h : x ∈ takeN n l) : x ∈ l := by
  induction n generalizing l with
  | zero => simp [takeN] at h
  | succ n ih =>
      cases l with
      | nil => simp [takeN] at h
      | cons y ys =>
          simp only [takeN, List.mem_cons] at h ⊢
          rcases h with hxy | htail
          · exact Or.inl hxy
          · exact Or.inr (ih htail)

end Lectern
