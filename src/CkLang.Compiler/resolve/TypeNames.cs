using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves a written type by its name and its arity, and each type it carries. Where a value's type stands, a name is
/// a type parameter of a scope around it, or a record, a data type, a leaf, an alias or a newtype; a newtype and its
/// alias of one name, as `String`, are told apart by whether type arguments are written. A type written through a
/// module, `Todo::Task`, is the type that module declares, and no other. A trait is no such type. Where
/// a trait stands, after `impl`, `composes` or `trait:`, a name is a trait. A guard's types may be either. Each place
/// refuses a name that is none of these as the checker does there today.
/// </summary>
public sealed class TypeNames(ResolverState state, HirSide side)
{
    private readonly ResolverState _state = state;

    private const string UnknownHelp = "This compiler knows the integer leaves and Bool of Floor.ckh, the aliases of the stdlib, String<N>, List<T, N> and the records and data types you declare so far.";

    /// <summary>A type where a value's type stands, as a parameter's, a field's or a `let`'s.</summary>
    public void Value(HirType type, Scope scope) => Named(type, scope, named => Of(named, scope) ?? Unknown(named));

    /// <summary>A type a guard names, `i32` or `Area` in `where T is i32 or Area`: a type or a trait.</summary>
    public void Guard(HirType type, Scope scope) => Named(type, scope, named =>
        (Symbol?)(named.Module is null ? _state.Declarations.Trait(named.Name.Text) : null) ?? Of(named, scope) ?? _state.Refusals.Refuse(named.Span,
            $"`{named.Name.Text}` is no trait and no type", "Guard with a trait the program or the stdlib declares, or with floor types.",
            ErrorCodes.UnknownType));

    /// <summary>A trait, refused by <paramref name="unknown"/> when its name is no trait.</summary>
    public void Trait(HirType type, Scope scope, Func<HirNamedType, UnresolvedSymbol> unknown) =>
        Named(type, scope, named => (Symbol?)(named.Module is null ? _state.Declarations.Trait(named.Name.Text) : null) ?? unknown(named));

    /// <summary>Each type among <paramref name="arguments"/>, where a value's type stands; a size names nothing.</summary>
    public void Arguments(IReadOnlyList<HirTypeArgument>? arguments, Scope scope)
    {
        foreach (var argument in arguments ?? [])
        {
            argument.Accept(new Argument(this, scope));
        }
    }

    /// <summary>
    /// The type <paramref name="named"/> names where a value's type stands, or null: a type parameter when it writes no
    /// type arguments, else the stdlib's or the program's type of its name and arity.
    /// </summary>
    public Symbol? Of(HirNamedType named, Scope scope) => named.Module is { } module
        ? _state.Declarations.Type(side, module.Text, named.Name.Text, named.Arguments is not null)
        : Of(named.Name.Text, named.Arguments is not null, scope);

    /// <summary>The type <paramref name="name"/> names where a value's type stands, written with type arguments when <paramref name="generic"/>, or null.</summary>
    public Symbol? Of(string name, bool generic, Scope scope)
    {
        if (!generic && scope.Type(name) is { } parameter)
        {
            return parameter;
        }

        var types = _state.Declarations.Types(name);
        return types.FirstOrDefault(type => Generic(type) == generic) ?? types.FirstOrDefault();
    }

    /// <summary>Whether <paramref name="type"/> declares type parameters.</summary>
    private static bool Generic(Symbol type) => SymbolNames.Of(type)?.Head?.Generics is not null;

    private UnresolvedSymbol Unknown(HirNamedType named) => _state.Refusals.Refuse(named.Span,
        $"the type `{named.Span.File.Slice(named.Span.Span)}` is not known here", UnknownHelp, ErrorCodes.UnknownType);

    /// <summary>Writes what <paramref name="resolve"/> answers for a named type, and resolves every type it carries where a value's type stands.</summary>
    private void Named(HirType type, Scope scope, Func<HirNamedType, Symbol> resolve) => type.Accept(new Walk(this, scope, resolve));

    private sealed class Walk(TypeNames names, Scope scope, Func<HirNamedType, Symbol> resolve) : IHirTypeVisitor<bool>
    {
        public bool VisitNamed(HirNamedType type)
        {
            names._state.Write(type.Symbol, resolve(type));
            names.Arguments(type.Arguments, scope);
            return true;
        }

        public bool VisitFunction(HirFnType type)
        {
            foreach (var parameter in type.Parameters)
            {
                names.Value(parameter, scope);
            }

            names.Value(type.Result, scope);
            return true;
        }

        public bool VisitUnion(HirUnionType type)
        {
            foreach (var side in type.Sides)
            {
                names.Value(side, scope);
            }

            return true;
        }
    }

    private sealed class Argument(TypeNames names, Scope scope) : IHirTypeArgumentVisitor<bool>
    {
        public bool VisitType(HirType type)
        {
            names.Value(type, scope);
            return true;
        }

        public bool VisitSize(HirSize size) => true;

        /// <summary>Each term of a sum names what a value's type would, a value parameter where it holds.</summary>
        public bool VisitSum(HirSum sum)
        {
            foreach (var term in sum.Terms)
            {
                names.Value(term, scope);
            }

            return true;
        }
    }
}
