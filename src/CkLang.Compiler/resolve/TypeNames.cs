using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves a written type by its name and its arity, and each type it carries. Where a value's type stands, a name is
/// a type parameter of a scope around it, or a record, a data type, a leaf, an alias or a newtype; a newtype and its
/// alias of one name, as `String`, are told apart by whether type arguments are written. A type written through a
/// module, `Todo::Task`, is the type that module declares, and no other; another module writes it only when a header of
/// that module declares it. A trait is no such type. Where a trait stands, after `impl`, `composes` or `trait:`, a name
/// is a trait. A guard's types may be either. A type argument written as a bare name that names no type may be a size
/// that names a module constant, `cells` of its own module or `Life::cells` of another, read as a constant reads in an
/// expression. Each place refuses a name that is none of these as the checker does there today. It reads the types of
/// one file, whose paths name the modules of its side.
/// </summary>
public sealed class TypeNames(ResolverState state, HirFile file)
{
    private readonly ResolverState _state = state;

    private readonly ModuleTable _modules = state.Declarations.Modules(file.Side);

    private const string SizeHelp =
        "A type argument is a type, a size such as `8`, or a constant of an integer type that names a size, as `cells` of `const cells: Int = 64;`.";

    private const string UnknownHelp = "This compiler knows the integer leaves and Bool of Floor.ckh, the aliases of the stdlib, String<N>, List<T, N> and the records and data types you declare so far.";

    /// <summary>A type where a value's type stands, as a parameter's, a field's or a `let`'s.</summary>
    public void Value(HirType type, Scope scope) => Named(type, scope, named => Reached(named, scope) ?? Unknown(named));

    /// <summary>A type a guard names, `i32` or `Area` in `where T is i32 or Area`: a type or a trait.</summary>
    public void Guard(HirType type, Scope scope) => Named(type, scope, named =>
        (Symbol?)BareTrait(named) ?? Reached(named, scope) ?? _state.Refusals.Refuse(named.Span,
            $"`{named.Name.Text}` is no trait and no type", "Guard with a trait the program or the stdlib declares, or with floor types.",
            ErrorCodes.UnknownType));

    /// <summary>A trait, refused by <paramref name="unknown"/> when its name is no trait.</summary>
    public void Trait(HirType type, Scope scope, Func<HirNamedType, UnresolvedSymbol> unknown) =>
        Named(type, scope, named => (Symbol?)BareTrait(named) ?? unknown(named));

    /// <summary>The trait a name written bare names; a name written through a module names none, since a module declares no trait.</summary>
    private TraitSymbol? BareTrait(HirNamedType named)
    {
        if (named.Module is not null)
        {
            return null;
        }

        return _state.Declarations.Trait(named.Name.Text);
    }

    /// <summary>
    /// Each type among <paramref name="arguments"/>, where a value's type stands; a size written as a number names
    /// nothing, and one written as a name names a module constant.
    /// </summary>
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
    public Symbol? Of(HirNamedType named, Scope scope)
    {
        var generic = named.Arguments is not null;
        if (named.Module is { } module)
        {
            return Of(module.Text, named.Name.Text, generic);
        }

        return Of(named.Name.Text, generic, scope);
    }

    /// <summary>The type <paramref name="name"/> that the module <paramref name="module"/> declares, written with type arguments when <paramref name="generic"/>, or null.</summary>
    public Symbol? Of(string module, string name, bool generic) => Chosen(_modules.Types(module, name), generic);

    /// <summary>
    /// The type <paramref name="named"/> names, as <see cref="Of(HirNamedType, Scope)"/> finds it, as this file reaches
    /// it: a type written through another module's path is one a header of that module declares, else refused. Null
    /// when it names no type.
    /// </summary>
    private Symbol? Reached(HirNamedType named, Scope scope)
    {
        if (Of(named, scope) is not { } type)
        {
            return null;
        }

        return Reach(named, type);
    }

    /// <summary><paramref name="item"/>, which <paramref name="named"/> names, as this file reaches it through the module the name is written through, if any.</summary>
    private Symbol Reach(HirNamedType named, Symbol item)
    {
        if (named.Module is not { } module || _modules.Module(module.Text) is not { } declaring)
        {
            return item;
        }

        return _state.Reach(file, declaring, named.Span, named.Name, item);
    }

    /// <summary>The type <paramref name="name"/> names where a value's type stands, written with type arguments when <paramref name="generic"/>, or null.</summary>
    public Symbol? Of(string name, bool generic, Scope scope)
    {
        if (!generic && scope.Type(name) is { } parameter)
        {
            return parameter;
        }

        return Chosen(_state.Declarations.Types(name), generic);
    }

    /// <summary>The one of <paramref name="candidates"/> that declares type parameters exactly when <paramref name="generic"/>, else the first.</summary>
    private static Symbol? Chosen(IReadOnlyList<Symbol> candidates, bool generic) =>
        candidates.FirstOrDefault(type => Generic(type) == generic) ?? candidates.FirstOrDefault();

    /// <summary>Whether <paramref name="type"/> declares type parameters.</summary>
    private static bool Generic(Symbol type) => SymbolNames.Of(type)?.Head?.Generics is not null;

    private UnresolvedSymbol Unknown(HirNamedType named) => _state.Refusals.Refuse(named.Span,
        $"the type `{named.Span.File.Slice(named.Span.Span)}` is not known here", UnknownHelp, ErrorCodes.UnknownType);

    /// <summary>
    /// A type argument or a term of a sum: a type, or, when it is a name without type arguments that names no type, the
    /// module constant it names as a size, `cells`, which the scope binds, or `Life::cells`, which its module declares;
    /// refused when it is neither.
    /// </summary>
    private void TypeOrSize(HirType type, Scope scope)
    {
        if (type is not HirNamedType { Arguments: null } named)
        {
            Value(type, scope);
            return;
        }

        if (Of(named, scope) is not null)
        {
            Value(named, scope);
            return;
        }

        var constant = named.Module is { } module
            ? _modules.Constant(module.Text, named.Name.Text)
            : scope.Value(named.Name.Text) as ConstSymbol;
        if (constant is null)
        {
            var refused = _state.Refusals.Refuse(named.Span, $"`{named.Span.File.Slice(named.Span.Span)}` names no type and no constant",
                SizeHelp, ErrorCodes.UnknownType);
            _state.Write(named.Symbol, refused);
            return;
        }

        _state.Write(named.Symbol, Reach(named, constant));
    }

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
            names.TypeOrSize(type, scope);
            return true;
        }

        public bool VisitSize(HirSize size) => true;

        /// <summary>Each term of a sum names what a type argument would, a value parameter or a constant where it holds.</summary>
        public bool VisitSum(HirSum sum)
        {
            foreach (var term in sum.Terms)
            {
                names.TypeOrSize(term, scope);
            }

            return true;
        }
    }
}
