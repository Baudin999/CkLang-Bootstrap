using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>What every part of one resolution shares: the phase it writes its slots with, the names every file sees, and its refusals.</summary>
public sealed class ResolverState(HirPhase phase, Declarations declarations, Refusals refusals)
{
    public Declarations Declarations { get; } = declarations;

    public Refusals Refusals { get; } = refusals;

    /// <summary>What this resolution wrote into <paramref name="slot"/>, read back before it seals.</summary>
    public T Read<T>(Slot<T> slot) => slot.Written(phase);

    /// <summary>
    /// Declares each of <paramref name="parameters"/> by <paramref name="declare"/>, which answers its symbol, and binds it
    /// in <paramref name="scope"/> by its name, the first of a name alone: a type parameter as a type, any other as a
    /// value. <paramref name="refuse"/> refuses each later one, which declares its own symbol, which no name reaches.
    /// </summary>
    public void BindOnce<TParameter>(IEnumerable<TParameter> parameters, Scope scope, Func<TParameter, Symbol> declare, Action<TParameter> refuse)
        where TParameter : HirParameter
    {
        var declared = new HashSet<string>(StringComparer.Ordinal);
        foreach (var parameter in parameters)
        {
            var symbol = declare(parameter);
            if (declared.Add(parameter.Name.Text))
            {
                scope.Bind(parameter.Name.Text, symbol);
            }
            else
            {
                refuse(parameter);
            }
        }
    }

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T symbol)
    {
        slot.Write(phase, symbol);
        return symbol;
    }
}
