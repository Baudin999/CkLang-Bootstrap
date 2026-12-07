namespace CkLang.Compiler.Ir;

/// <summary>
/// The stack a run of the program needs, counted once where its frames are laid out. <see cref="Deepest"/> is the chain
/// of calls from its root, its first function, that takes the most bytes together, each function on it once, in the
/// order the chain first reaches it. <see cref="Frames"/> holds, for function i of the program, how many of its frames
/// that chain holds at once: 0 for a function off it. The calls allow a chain whose every function holds no more frames
/// than its `rec&lt;N&gt;` allows in one run of its recursion: a call from a function that holds the recursion's counts
/// counts one more level of its callee, one count for each function of the recursion across its instances, and a call
/// from one that holds none starts a run afresh, so a run nested in another runs once for each level around it and
/// their bounds multiply. <see cref="Bytes"/> is every byte the run takes on the stack: what the root's entry takes,
/// that chain, and the most a call into the crt takes past it, <see cref="IrTarget.CrtBytes"/>. The crt maps and
/// commits exactly those bytes as the run's own stack before the entry runs.
/// </summary>
public sealed record IrStack(IReadOnlyList<long> Frames, IReadOnlyList<int> Deepest, long Bytes);
