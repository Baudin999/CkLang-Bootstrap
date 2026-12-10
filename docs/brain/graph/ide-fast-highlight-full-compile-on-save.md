---
kind: information
subjects: [ide]
named-by: user
born: 2026-12-10
session: 86d43508-59f6-4130-9636-7b835bccbf4e
---
# The IDE highlights with the lexer on every edit and runs the full compile on save

The CkLang IDE starts simple: a file tree, a text editor with syntax highlighting, a side bar that shows a record's plex
layout when you click it, a side bar that shows how a function's call stack is laid out, and a function's generated
assembly on request. It lives in this repo as CkLang.IDE projects, a web IDE: a local C# server that uses
CkLang.Compiler as a library, and a page that edits with CodeMirror.

It starts as a verb of ckc, in the user's words "ckc ide --path <path> --stdlib <path>", and the stdlib defaults to our
stdlib, as it does for every ckc verb.

Highlighting comes from ckc's own lexer, never from a second grammar. On every edit only the lexer runs. The rest of the
pipeline, with its proofs and checks, runs when the file is saved.

## Why
In the user's words: "the IDE needs fast highlighting while the compiler needs real proofs and checking. So run the
highlighting fast and on save we run the rest."

## Edges
- refines -> ide-shows-what-the-compiler-knows
- relates-to -> error-sink
- relates-to -> ckc-memory
