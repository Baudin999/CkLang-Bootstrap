---
kind: idea
subjects: [mutation-and-lists, calls-and-lambdas]
named-by: agent
born: 2026-10-06
---
# A parameter is read-only unless it is declared mut; a mut parameter writes the caller's place in place

`fn post(mut ring: Ring<M, N>, message: M) -> MailTicket` may write `ring`, and the write lands in the place the caller
passed, with no copy in and no copy out. The call says so where it happens, as every write in CkLang does:
`post(mut mail, m)`, or `mut mail.post(m)` in the dot form, the way `mut x with v` heads a write of x. The place must
be one the caller may write: a let mut, a mut parameter, a mut for element or a mut match binding. One call passes a
place mut at most once and reads it through no other argument. A parameter without mut stays read-only, and mut through
it is refused.

It is the parameter form of `mut for` and `mut match`: mut always means this place, written where it lies.

## Why
The user wants the actor's ring in the stdlib as a generic `Ring<M, N>`. Without a mut parameter every ring operation
copies the whole ring out of the actor and back in, twice per send, which Law 5's step counts and Law 4's exactness
cannot accept. Marking the call keeps the glance true: a reader sees which argument the call writes.

## Edges
- refines -> mut-for-element-in-place
- relates-to -> mut-match-binds-a-place
- relates-to -> ring-lives-in-the-stdlib
