using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The assembly labels of one function: its blocks' labels and its code points', and fresh ones for a leaf's own
/// branches, each local to the object and quoted as its function's symbol is; and where each of its jumps goes.
/// </summary>
public sealed class FunctionLabels(string symbol)
{
    private int _fresh;

    public string Of(IrLabel label) => X86Names.Quoted($".L{symbol}_{label.Name}");

    /// <summary>The label a jump to <paramref name="destination"/> goes to: its block's, or its raise's stub.</summary>
    public string Of(IrDestination destination)
    {
        if (destination is IrDestination.Raise raise)
        {
            return X86Emitter.RaiseSymbol(raise.Kind);
        }

        return Of(((IrDestination.Block)destination).Label);
    }

    public string Fresh(string stem) => Of(new IrLabel($"{stem}_{_fresh++}"));
}
