; Gutter runnables — ▶ buttons that bind to the tagged tasks in .zed/tasks.json.
;
; The runnable granularity is honest about the runtime: ckc compiles and runs
; a STONE (the file's directory — app + stdlib closure), so every button runs
; its enclosing stone; `ckc test` runs all of the app's `test fn`s.

; every in-language `test fn` → run the stone's test suite
(
  (function
    "test"
    name: (function_identifier (identifier) @run))
  (#set! tag "ck-test")
)

; `fn main` → run the stone
(
  (function
    name: (function_identifier (identifier) @run))
  (#eq? @run "main")
  (#set! tag "ck-run")
)

; `actor Main` → run the stone (actor-shaped corpus apps have no `fn main`)
(
  (actor_declaration
    name: (type_identifier (identifier) @run))
  (#eq? @run "Main")
  (#set! tag "ck-run")
)

; the module header → front-end check of this file
(
  (module_declaration
    name: (module_identifier (identifier) @run))
  (#set! tag "ck-check")
)
