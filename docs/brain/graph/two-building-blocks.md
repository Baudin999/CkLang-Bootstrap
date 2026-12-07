---
kind: information
subjects: [goals-and-principles, traits-and-guards, effects-and-config]
named-by: user
born: 2026-12-07
session: b3a2dfd8-8edb-4e20-bd50-d138c4a8d989
---
# CkLang has two building blocks, traits and effects, and forces the right engineering through them

CkLang is a powerful language that also forces good engineering practice, so that an AI writing it does the right thing
because the language leaves no other way. Everything is built from two blocks: traits give a type its behaviour, and
effects give code its access to the world, injected and mockable. A larger feature is sugar over the two, never a third
mechanism: a domain type is a newtype with traits, and an actor is a newtype with traits and effects.

## Why
In the user's words: "CkLang is not only a very powerful language, it also forced good engineering practices. It needs
to force an AI to do the right thing. And we have 2 building blocks: traits and effects."

## Edges
- refines -> ai-from-day-one
- relates-to -> domain-type-newtype-trait
- relates-to -> effects-injected
