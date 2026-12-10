---
kind: information
subjects: [module, effects-and-config]
named-by: user
born: 2026-12-10
session: cb426912-cd97-4f24-8496-30c03d054451
---
# A module's public things go in its .ckh header; private things and the implementation go in its .ck

That's our pattern, .ck and .ckh files. We declare public things in the header file and private things plus the
implementation in the .ck file. An effect's header declares the effect and the errors its operations can return:
Terminal.ckh declares `effect Console` with EndOfInput and LineTooLong, Files.ckh declares `effect File` with
NotFound, NoAccess and TooLarge. Names stay program-wide, as Law 2 says, so a module is not named like its effect, and
an error that means the same for two effects, such as NotFound, is declared once and named by both.

## Why
A reader learns what a module offers, and what can go wrong, from its header alone, without reading the implementation.

## Edges
- relates-to -> header-const-is-public
- relates-to -> functional-error-in-union
- relates-to -> provider-carries-its-mock
