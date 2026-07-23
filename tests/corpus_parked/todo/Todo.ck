// Todo — the domain, and only the domain: what a task is and how the store can
// fail. No behaviour, no actor, no presentation.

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
