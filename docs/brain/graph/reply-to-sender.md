---
kind: idea
subjects: [actors]
named-by: user
born: 2026-10-07
session: 2f6c5c7f-1ba9-43dc-86e5-91c020815b94
---
# A receive's return value is its answer, and a receive that answers must be awaited; a receive returning Unit is fire-and-forget

`let count = await Supervisor::SendMessage<CounterStore>(m);` takes the answer of CounterStore's receive. One SendMessage
takes two paths, and the receive's answer type picks which: when the receive returns Unit the send is fire-and-forget and
awaiting it is refused; when the receive answers something the send must be awaited, and a plain send to it is refused.
There is one name, not two operations, because the compiler knows the receive's type and a second name would only repeat it.

## Edges
- part-of -> bounded-actors
- refines -> await-frames
