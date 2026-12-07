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
    /// Binds <paramref name="name"/>, written at <paramref name="at"/>, to <paramref name="symbol"/> in
    /// <paramref name="scope"/>: the one place a name is declared in a body or a signature, so the one place nothing
    /// shadows. A name the program already gives a meaning is refused: a module, a type, a trait or an effect, a
    /// function or a constant of the module, a parameter, a local, or a type parameter in scope. A type parameter is
    /// refused against the type parameters around it alone, since Declarations refuses it against the type namespace.
    /// The name binds all the same, so its reads do not refuse again. `_` binds nothing a read reaches.
    /// </summary>
    public void Bind(Scope scope, HirSpan at, Token name, Symbol symbol)
    {
        if (!name.Is(Syntax.Discard) && Earlier(scope, name.Text, symbol) is { } earlier)
        {
            Refusals.Shadows(at, name, earlier);
        }

        scope.Bind(name.Text, symbol);
    }

    /// <summary>The declaration that already gives <paramref name="name"/> a meaning where <paramref name="symbol"/> is bound in <paramref name="scope"/>, or null.</summary>
    private Symbol? Earlier(Scope scope, string name, Symbol symbol)
    {
        if (symbol is TypeParameterSymbol)
        {
            return scope.Type(name);
        }

        return scope.Value(name) ?? scope.Type(name) ?? Declarations.Named(name);
    }

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T symbol)
    {
        slot.Write(phase, symbol);
        return symbol;
    }
}
