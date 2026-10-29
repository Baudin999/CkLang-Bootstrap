namespace CkLang.Compiler.Ir;

/// <summary>
/// The stack a program needs, counted once where its frames are laid out. <see cref="Functions"/> holds, for function
/// i of the program, how many of its frames are live at once and the other functions it calls. <see cref="Deepest"/> is
/// the chain of calls from the entry, its first function, that takes the most bytes together. <see cref="Bytes"/> is
/// every byte the program takes on the stack: what the entry takes, that chain, each function of it as often as its
/// frames stack, and the most a raise takes past it. The program reserves exactly those bytes as its own stack.
/// </summary>
public sealed record IrStack(IReadOnlyList<IrStackFunction> Functions, IReadOnlyList<int> Deepest, long Bytes)
{
    /// <summary>
    /// The bytes that lie before the region, from an address aligned to <see cref="IrTarget.StackAlignment"/>, so that
    /// its top, where `_start` switches to it, lands on one. They belong to no stack.
    /// </summary>
    public int Below => (int)((IrTarget.StackAlignment - (Bytes % IrTarget.StackAlignment)) % IrTarget.StackAlignment);
}
