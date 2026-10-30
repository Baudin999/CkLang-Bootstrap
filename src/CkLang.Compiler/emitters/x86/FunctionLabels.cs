using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The assembly labels of one function: its blocks' labels, and fresh ones for a check's own branches, each local to the
/// object and quoted as its function's symbol is.
/// </summary>
public sealed class FunctionLabels(string symbol)
{
    private int _fresh;

    public string Of(IrLabel label) => X86Names.Quoted($".L{symbol}_{label.Name}");

    public string Fresh(string stem) => Of(new IrLabel($"{stem}_{_fresh++}"));
}
