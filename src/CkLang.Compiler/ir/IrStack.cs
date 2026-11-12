namespace CkLang.Compiler.Ir;

/// <summary>
/// The stack a program needs, counted once where its frames are laid out. <see cref="Frames"/> holds, for function i
/// of the program, how many of its frames are live at once in one chain: 1 for a function on no call cycle, and on a
/// cycle as often as the levels of the recursions around it stack it, as <c>StackAccount</c> counts them. <see cref="Deepest"/> is the chain of calls
/// from the entry, its first function, that takes the most bytes together, each function of a cycle on it once.
/// <see cref="Bytes"/> is every byte the program takes on the stack: what the entry takes, that chain, each function of
/// it as often as its frames stack, and the most a raise takes past it. The crt maps and commits exactly those bytes as
/// the program's own stack before its entry runs.
/// </summary>
public sealed record IrStack(IReadOnlyList<long> Frames, IReadOnlyList<int> Deepest, long Bytes);
