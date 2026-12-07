/-
  Publication state machine.

  A document may only become `published` from `validated`. The proofs are small, but they
  are the ones that matter: the invariant is a property of the transition function, not of
  a comment above it.
-/

import Lectern.Basic

namespace Lectern

inductive State where
  | registered
  | validated
  | published
  | rejected
deriving DecidableEq, Repr

inductive Action where
  | validate
  | publish
  | unpublish
  | reject
deriving DecidableEq, Repr

/-- The only permitted transitions. Anything else is rejected by returning `none`. -/
def step : State → Action → Option State
  | .registered, .validate => some .validated
  | .published, .unpublish => some .validated
  | .validated, .publish => some .published
  | _, .reject => some .rejected
  | _, _ => none

/-- Publication is impossible without validation. -/
theorem publish_requires_validated (s : State) (h : step s .publish = some .published) :
    s = .validated := by
  match s with
  | .registered => cases h
  | .validated => rfl
  | .published => cases h
  | .rejected => cases h

/-- A registered document cannot jump to published. -/
theorem no_direct_publish : step .registered .publish = none := rfl

/-- Unpublishing returns to the validated state, so republishing is a validated transition. -/
theorem unpublish_returns_validated : step .published .unpublish = some .validated := rfl

end Lectern
