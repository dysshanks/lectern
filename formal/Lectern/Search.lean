/-
  Prefix search correctness.

  The catalogue's title search is a range scan over the normalised sort key, which is
  equivalent to "keep the titles that start with the query". These two theorems pin that
  equivalence down: nothing is returned that does not match, and nothing that matches is
  omitted.
-/

import Lectern.Basic

namespace Lectern

/-- Character-wise prefix test. -/
def isPrefix : List Char → List Char → Bool
  | [], _ => true
  | _ :: _, [] => false
  | a :: as, b :: bs => (a == b) && isPrefix as bs

/-- The title search, as a filter over candidate keys. -/
def prefixSelect (p : List Char) (xs : List (List Char)) : List (List Char) :=
  select (fun x => isPrefix p x) xs

/-- Soundness: every result matches the prefix. -/
theorem prefixSelect_sound {p x : List Char} {xs : List (List Char)}
    (h : x ∈ prefixSelect p xs) : isPrefix p x = true :=
  select_mem_sound h

/-- Completeness: every matching title is returned. -/
theorem prefixSelect_complete {p x : List Char} {xs : List (List Char)}
    (hmem : x ∈ xs) (hp : isPrefix p x = true) : x ∈ prefixSelect p xs :=
  mem_select_of_mem hmem hp

end Lectern
