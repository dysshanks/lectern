/-
  Lectern — formal model of the catalogue's core invariants.

  This module is the library root: it imports every proof module so `lake build Lectern`
  checks the whole set, and so the conformance executable has one entry point.
-/

import Lectern.Basic
import Lectern.Pagination
import Lectern.Search
import Lectern.Cache
import Lectern.Storage
import Lectern.Complexity
