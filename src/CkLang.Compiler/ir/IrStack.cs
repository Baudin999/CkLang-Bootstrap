namespace CkLang.Compiler.Ir;

/// <summary>
/// The stack a run of the program needs, counted once where its frames are laid out. <see cref="Deepest"/> is the chain
/// of calls from its root, its first function, that takes the most bytes together, as <see cref="IrFunction.Chain"/>
/// holds it for the root. The calls allow a chain whose every function holds no more frames than its `rec&lt;N&gt;`
/// allows in one run of its recursion: a call from a function that holds the recursion's counts counts one more level
/// of its callee, one count for each function of the recursion across its instances, and a call from one that holds
/// none starts a run afresh, so a run nested in another runs once for each level around it and their bounds multiply.
/// <see cref="Bytes"/> is every byte the run takes on the stack: what the root's entry takes, that chain, and the most a
/// call into the crt takes past it, <see cref="IrTarget.CrtBytes"/>. The crt maps and commits exactly those bytes as the
/// run's own stack before the entry runs.
/// </summary>
public sealed record IrStack(IrChain Deepest, long Bytes);
