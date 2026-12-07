using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Emitters.X86;

/// <summary>
/// The assembly labels of one function: those of its code points and its logs, each local to the object and quoted as
/// its function's symbol is; and where each of its jumps goes.
/// </summary>
public sealed class FunctionLabels(string symbol)
{
    public string Of(IrLabel label) => X86Names.Quoted($".L{symbol}_{label.Name}");

    /// <summary>The label a jump to <paramref name="destination"/> goes to: its block's, or its raise's stub.</summary>
    public string Of(IrDestination destination)
    {
        if (destination is IrDestination.Raise raise)
        {
            return X86Emitter.RaiseSymbol(raise.Kind);
        }

        return Of(((IrDestination.Point)destination).Label);
    }
}
