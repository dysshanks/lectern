/-
  Conformance vector generator.

  Emits JSON that the Rust test suite consumes, so the implementation is checked against
  the specification rather than against its own expectations. Regenerate with:

      cd formal && lake exe conformance > conformance/pagination.json
-/

import Lectern.Pagination
import Lectern.Search
import Lectern.Cache
import Lectern.Storage

open Lectern

def jsonEntry (e : Entry) : String :=
  "{\"key\":" ++ toString e.key ++ ",\"id\":" ++ toString e.id ++ "}"

def jsonEntries (es : List Entry) : String :=
  "[" ++ String.intercalate "," (es.map jsonEntry) ++ "]"

/--
Four entries with a duplicate key: the tie-break on id is what must hold, and the second
page must start at the entry after `(2,2)`.
-/
def sample : List Entry :=
  [{ key := 1, id := 1 }, { key := 2, id := 2 }, { key := 2, id := 3 }, { key := 3, id := 4 }]

def main : IO Unit := do
  let page1 := pageOf sample none 2
  let page2 := pageOf sample (some { key := 2, id := 2 }) 2
  let cache : Cache := { keys := [7, 8], cap := 2 }
  let cacheAfter := cache.insert 9
  IO.println <|
    "{\"limit\":2,\"items\":" ++ jsonEntries sample
      ++ ",\"page1\":" ++ jsonEntries page1
      ++ ",\"page2\":" ++ jsonEntries page2
      ++ ",\"cache_capacity\":2,\"cache_after_insert\":" ++ toString cacheAfter.keys.length
      ++ ",\"published_requires_validated\":true}"
