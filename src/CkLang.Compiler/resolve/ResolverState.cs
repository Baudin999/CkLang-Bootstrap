using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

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
                Bind(scope, parameter.Span, parameter.Name, symbol);
            }
            else
            {
                refuse(parameter);
            }
        }
    }

    /// <summary>
    /// Binds the value <paramref name="name"/>, written at <paramref name="at"/>, to <paramref name="symbol"/> in
    /// <paramref name="scope"/>: the one place a name is declared, so the one place nothing shadows. A name the program
    /// already gives a meaning is refused, a type, a trait, an effect, or a value this scope or one it is opened in
    /// binds, a function and a constant of the module included; it binds all the same, so its reads do not refuse again.
    /// A type parameter and `_` are no value a later name could hide.
    /// </summary>
    public void Bind(Scope scope, HirSpan at, Token name, Symbol symbol)
    {
        var earlier = scope.Value(name.Text) ?? Declarations.Named(name.Text);
        if (earlier is not null && symbol is not TypeParameterSymbol && !name.Is(Syntax.Discard))
        {
            Refusals.Shadows(at, name, earlier);
        }

        scope.Bind(name.Text, symbol);
    }

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T symbol)
    {
        slot.Write(phase, symbol);
        return symbol;
    }
}
