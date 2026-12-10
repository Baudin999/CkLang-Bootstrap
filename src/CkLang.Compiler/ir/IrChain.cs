namespace CkLang.Compiler.Ir;

/// <summary>
/// The deepest chain of calls down from a function a call enters afresh, its own frame first: each function on it once,
/// by its place in the program, in the order the chain first reaches it; how many of its frames the chain holds at once,
/// in the same order; and <see cref="Bytes"/>, every byte those frames take on the stack, each with the return address
/// its call pushes and the registers it saves.
/// </summary>
public sealed record IrChain(IReadOnlyList<int> Functions, IReadOnlyList<long> Frames, long Bytes);
