namespace CkLang.Compiler.Ir;

/// <summary>
/// One value in a function's region. Slot i lies where the region layout puts slot i, in the region of
/// <see cref="Function"/>, a function's symbol, or of the function being lowered when that is null. A specialized
/// callee names its caller's slots this way: its parameters are the caller's places.
/// </summary>
public readonly record struct IrSlot(int Index, string? Function = null)
{
    /// <summary>This slot named from outside its function, whose symbol is <paramref name="function"/> when it names none yet.</summary>
    public IrSlot In(string function) => this with { Function = Function ?? function };
}
