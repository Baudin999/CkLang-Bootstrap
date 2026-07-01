// Todo — the domain, and only the domain: what a task is and how a store can
// fail. No capability, no store, no policy. The `TaskStore` effect lives in its
// own module (Store.ck); a provider lives in TodoMem.ck.

mod Todo

record Task composes Equals {
  id:    i64,
  title: String,
  done:  Bool,
}

data TaskErr composes Error {
  NotFound(i64),
  Full,
}
