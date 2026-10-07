# fit-visitor-dead

Review finding did not hold: flow/CallFold.cs calls KnownValues.Fit with Bool types, so Fitting's VisitBool runs; Fitting stays

- Kind: finding
- Named-by: agent
- Born: 2026-10-07

## Edges
- questions -> type-visitors-built
- refuted-by -> commit:1ac11f32
