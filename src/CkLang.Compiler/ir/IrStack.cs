namespace CkLang.Compiler.Ir;

/// <summary>
/// The stack a program needs, counted once where its frames are laid out. <see cref="Frames"/> holds, for function i of
/// the program, how many of its frames <see cref="Deepest"/> holds at once: 0 for a function off it, 1 for one on no
/// call cycle. Each function that bounds itself counts its levels with the N of its `rec&lt;N&gt;`, one count across
/// its instances while the calls between them pass it on, so the instances on the chain run at most N levels together,
/// one each and the levels left on the one that stacks the most bytes per level. On a cycle, a function of a recursion
/// no call inside it starts afresh, a head, takes its levels, and every other function takes the levels of the heads
/// whose path it lies on, times the bound of each recursion nested around it on that path. <see cref="Deepest"/> is the
/// chain of calls from the entry, its first function, that takes the most bytes together, each function of a cycle on
/// it once. <see cref="Bytes"/> is every byte the program takes on the stack: what the entry takes, that chain, each
/// function of it as often as its frames stack, and the most a raise takes past it. The crt maps and commits exactly
/// those bytes as the program's own stack before its entry runs.
/// </summary>
public sealed record IrStack(IReadOnlyList<long> Frames, IReadOnlyList<int> Deepest, long Bytes);
