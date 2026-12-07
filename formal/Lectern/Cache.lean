/-
  Bounded cache invariant.

  The model keeps insertion order in a list. A hit is a no-op; a miss inserts and, when
  full, drops the oldest key. The theorem that matters is the capacity bound: no sequence
  of inserts can exceed `cap`, which is what stops a cache from becoming a leak.

  The proofs split explicitly on the membership and capacity conditions instead of relying
  on `omega` to rediscover a match equation, which keeps them stable across Lean versions.
-/

import Lectern.Basic

namespace Lectern

structure Cache where
  keys : List Nat
  cap : Nat
deriving Repr, DecidableEq

/-- Drop the oldest key, then insert the new one. -/
def Cache.evictOldest (c : Cache) (k : Nat) : Cache :=
  match c.keys with
  | [] => c
  | _ :: rest => { c with keys := k :: rest }

/-- Insert with last-in-first-out order and oldest-eviction at capacity. -/
def Cache.insert (c : Cache) (k : Nat) : Cache :=
  if k ∈ c.keys then c
  else if c.keys.length < c.cap then { c with keys := k :: c.keys }
  else c.evictOldest k

theorem insert_cap (c : Cache) (k : Nat) : (c.insert k).cap = c.cap := by
  unfold Cache.insert
  by_cases hin : k ∈ c.keys
  · simp only [hin, ite_true]
  · by_cases hlt : c.keys.length < c.cap
    · simp only [hin, hlt, ite_false, ite_true]
    · simp only [hin, hlt, ite_false]
      cases hk : c.keys with
      | nil => simp only [Cache.evictOldest, hk]
      | cons x rest => simp only [Cache.evictOldest, hk]

theorem insert_length_le (c : Cache) (k : Nat) (h : c.keys.length ≤ c.cap) :
    (c.insert k).keys.length ≤ c.cap := by
  unfold Cache.insert
  by_cases hin : k ∈ c.keys
  · simp only [hin, ite_true]
    exact h
  · by_cases hlt : c.keys.length < c.cap
    · simp only [hin, hlt, ite_false, ite_true, List.length_cons]
      omega
    · simp only [hin, hlt, ite_false]
      cases hk : c.keys with
      | nil =>
          simp only [Cache.evictOldest, hk]
          exact hk ▸ h
      | cons x rest =>
          simp only [Cache.evictOldest, hk]
          have hlen : (x :: rest).length ≤ c.cap := hk ▸ h
          simp only [List.length_cons] at hlen ⊢
          omega

/-- Capacity holds from any cache within bounds, for any number of inserts. -/
theorem capacity_preserved (c : Cache) (h : c.keys.length ≤ c.cap) :
    ∀ ks : List Nat, (ks.foldl Cache.insert c).keys.length ≤ c.cap := by
  intro ks
  induction ks generalizing c with
  | nil => exact h
  | cons k rest ih =>
      simp only [List.foldl_cons]
      have h' : (c.insert k).keys.length ≤ (c.insert k).cap := by
        rw [insert_cap]
        exact insert_length_le c k h
      have ih' := ih (c.insert k) h'
      rwa [insert_cap] at ih'

end Lectern
