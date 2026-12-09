---
kind: information
subjects: [actors, memory-layout]
named-by: claude
born: 2026-12-09
session: b946faf9-7b0e-4510-80ef-dad4698fcba8
---
# Mailbox is a trait; an UnorderedMailbox takes any free slot, an OrderedMailbox, the default, starts its calls in send order

A receive's calls live in a mailbox of N slots. A call paused at an await keeps its slot, its frame, until its answer
comes and the call ends, so slots free up out of order. An actor's receive knows only the trait `Mailbox`: post a
call, take the next call, keep a paused call's slot, free a slot. Two impls of it:

- `UnorderedMailbox`: a send takes any free slot, and the mailbox is full only when every slot is held. A turn starts
  calls in slot order, so two messages from one sender may run in the other order.
- `OrderedMailbox`: an UnorderedMailbox plus a queue of slot indexes in send order; a turn pops the index of the next
  call. Two messages from one sender run in the order they were sent.

OrderedMailbox is the default. The config picks the other per actor:
`config { actors: [ Ping, Pong { mailbox: UnorderedMailbox } ] }`.

A plain `Ring` is a different thing: a write head and a read head, strict order, and the next slot must be free. It
fits a mailbox badly, because a paused call would block the write head while other slots are free.

## Why
The user: "the power of a mailbox is take a free slot", and giving up processing order is acceptable there. Order is
kept in a separate queue only where it is wanted: "make OrderedMailbox the default, let's configure it in the config",
"as long as you have Mailbox be a trait and make sure that actors only receive a Mailbox". Erlang and Akka keep two
messages from one sender in order, and programs lean on that without noticing; a newer message that runs first is a bug
nobody sees in the code that sends.

## Edges
- refines -> mailbox-ring-is-frames
- refines -> receive-ring-per-message
- relates-to -> list-model
- relates-to -> inbox-overflow-crashes
