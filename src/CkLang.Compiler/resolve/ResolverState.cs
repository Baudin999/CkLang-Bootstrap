using CkLang.Compiler.Foundation;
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
    /// function or a constant of the module, a parameter, a local, or a type parameter in scope. A name of the type
    /// namespace is seen from its own side alone: a type parameter of a stdlib generic gives a project type no second
    /// meaning, and a stdlib unit does not see the project's types. The name binds all the same, so its reads do not
    /// refuse again. `_` binds nothing a read reaches.
    /// </summary>
    public void Bind(Scope scope, HirSpan at, Token name, Symbol symbol)
    {
        if (!name.Is(Syntax.Discard) && Earlier(scope, name.Text) is { } earlier)
        {
            Refusals.Shadows(at, name, earlier);
        }

        scope.Bind(name.Text, symbol);
    }

    /// <summary>The declaration that already gives <paramref name="name"/> a meaning where it is bound in <paramref name="scope"/>, or null.</summary>
    private Symbol? Earlier(Scope scope, string name)
    {
        return scope.Value(name) ?? scope.Type(name) ?? Declarations.Named(name, scope.Side);
    }

    /// <summary>
    /// <paramref name="item"/>, which <paramref name="member"/>, written in <paramref name="reader"/> at
    /// <paramref name="at"/>, names through the path of <paramref name="module"/>: the item itself when the reader is a
    /// file of that module or a stdlib unit, or when a header of the module declares it, since a module's header is its
    /// public surface. Any other is the module's own, and refused. A refused item stays as it was refused.
    /// </summary>
    public Symbol Reach(HirFile reader, ModuleSymbol module, HirSpan at, Token member, Symbol item)
    {
        if (item is UnresolvedSymbol || reader.Side == HirSide.Stdlib || reader.Module.Name.Text == module.Name)
        {
            return item;
        }

        if (Declarations.Modules(reader.Side).Exposes(module.Name, member.Text))
        {
            return item;
        }

        return Refusals.Refuse(at, member, $"`{module.Name}::{member.Text}` is not in the header of `{module.Name}`, so only `{module.Name}` reaches it",
            $"Declare `{member.Text}` in the header of `mod {module.Name}`, a `.ckh` file, to make it public, or reach it from inside `{module.Name}`.",
            ErrorCodes.NotPublic);
    }

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T symbol)
    {
        slot.Write(phase, symbol);
        return symbol;
    }
}
