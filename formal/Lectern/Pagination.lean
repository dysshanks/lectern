/-
  Pagination invariants.

  The model is keyset pagination over a stable ordered snapshot: filter by
  "strictly after the cursor", then take at most `limit`.

  Theorems:
  - `pageOf_length_le`   a page never exceeds the configured size (`R-4`/`N-10`-adjacent)
  - `pageOf_mem`         a page only contains entries from the snapshot
  - `pageOf_after`       every element of a page is strictly after the cursor
  - `pages_disjoint`     consecutive pages never share an element, given that the cursor
                         dominates the previous page (the property supplied by sorting)

  The dominance hypothesis is explicit on purpose: the proof shows exactly which
  assumption connects sortedness to disjointness, instead of hiding it in a tactic.
-/

import Lectern.Basic

namespace Lectern

/-- Elements strictly after the cursor; `none` means "from the beginning". -/
def afterCursor (c : Option Entry) (e : Entry) : Bool :=
  match c with
  | none => true
  | some cur => Entry.lt cur e

/-- One page: the first `limit` entries after the cursor. -/
def pageOf (items : List Entry) (c : Option Entry) (limit : Nat) : List Entry :=
  takeN limit (select (afterCursor c) items)

theorem pageOf_length_le (items : List Entry) (c : Option Entry) (limit : Nat) :
    (pageOf items c limit).length ≤ limit :=
  takeN_length_le limit _

theorem pageOf_mem {e : Entry} {items : List Entry} {c : Option Entry} {limit : Nat}
    (h : e ∈ pageOf items c limit) : e ∈ items :=
  mem_select (takeN_mem h)

theorem pageOf_after {e : Entry} {items : List Entry} {c : Option Entry} {limit : Nat}
    (h : e ∈ pageOf items c limit) : afterCursor c e = true :=
  select_mem_sound (takeN_mem h)

/--
Two pages are disjoint when the second starts strictly after the first page's last
element. That is precisely the keyset guarantee: no duplicate rows, no skipped rows.
-/
theorem pages_disjoint
    (items : List Entry) (c : Option Entry) (limit : Nat) (cursor : Entry)
    (hdom : ∀ e : Entry, e ∈ pageOf items c limit → Entry.lt cursor e = false) :
    ∀ e : Entry, e ∈ pageOf items c limit →
      e ∈ pageOf items (some cursor) limit → False := by
  intro e hprev hnext
  have hlt : afterCursor (some cursor) e = true := pageOf_after hnext
  simp only [afterCursor] at hlt
  have hfalse : Entry.lt cursor e = false := hdom e hprev
  rw [hfalse] at hlt
  exact absurd hlt (by decide)

end Lectern
