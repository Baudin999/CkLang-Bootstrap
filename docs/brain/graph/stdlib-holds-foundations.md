---
kind: information
subjects: [stdlib, actors]
named-by: user
born: 2026-12-10
session: a08a6989-c588-447a-ab92-436617f93421
---
# The foundations are in the stdlib, the actual actors of a project are in the project

Http is something in the stdlib. A foundation, such as the web listener that polls the transport, may be an actor
declared in the stdlib, its state a field of its record, the way a mailbox's slots and frames live in their actor's
record. The project's roster lists it as it lists any actor. The actors a project writes, its domain, live in the
project.

## Why
The stdlib is the same for every project and is compiled once, so a foundation built there costs nothing per project,
and state lives where CkLang already keeps state: in an actor's record. The compiler then writes only what is the
project's own, such as the routing table.

## Edges
- refines -> actor-roster-in-project
- relates-to -> web-verbs-are-receives
- relates-to -> ring-lives-in-the-stdlib
