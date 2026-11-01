# Which x86 CPUs does a CkLang program run on?

## The situation

Finding the first empty slot of a list uses the instruction `tzcnt`, which counts zero bits. It exists on every Intel
CPU since 2013 (Haswell) and every AMD since 2012. On an older CPU the same bytes run as an older instruction, `bsf`,
which gives a wrong answer when every slot in a 64-slot word is filled. Nothing says which CPUs we target.

## The answers

**A. Target x86-64-v3**, Haswell and later: `tzcnt`, AVX2 and more. The compiler may use those instructions freely.

**B. Target plain x86-64.** Then `pos()` uses `bsf` with a check for the full word, a little slower.

## My recommendation: A

Every machine we run on has it, this one included, and it frees later work, vector loops over lists for one.

## Your answer

A or B:
