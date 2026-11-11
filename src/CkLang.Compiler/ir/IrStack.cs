namespace CkLang.Compiler.Ir;

/// <summary>
/// The stack a program needs, counted once where its frames are laid out. <see cref="Frames"/> holds, for function i
/// of the program, how many of its frames are live at once in one chain: the N of its `rec&lt;N&gt;` when it lies on a
/// call cycle, through itself alone or through others, and 1 for any other. <see cref="Deepest"/> is the chain of calls
/// from the entry, its first function, that takes the most bytes together, each function of a cycle on it once.
/// <see cref="Bytes"/> is every byte the program takes on the stack: what the entry takes, that chain, each function of
/// it as often as its frames stack, and the most a raise takes past it. The crt maps and commits exactly those bytes as
/// the program's own stack before its entry runs.
/// </summary>
public sealed record IrStack(IReadOnlyList<long> Frames, IReadOnlyList<int> Deepest, long Bytes);
