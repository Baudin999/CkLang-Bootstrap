using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves a written type by its name and its arity, and each type it carries. Where a value's type stands, a name is
/// a type parameter of a scope around it, or a record, a data type, a leaf, an alias or a newtype; a newtype and its
/// alias of one name, as `String`, are told apart by whether type arguments are written. A type written through a
/// module, `Todo::Task`, is the type that module declares, and no other. Bare or through its module, another module
/// writes a type, a trait or a constant only when a header declares it, and a header names only what headers declare,
/// as <see cref="ResolverState.Reach"/> holds. A trait is no such type. Where a trait stands, after `impl`, `composes` or `trait:`, a name
/// is a trait. A guard's types may be either. A type argument written as a bare name that names no type may be a size
/// that names a module constant, `cells` of its own module or `Life::cells` of another, read as a constant reads in an
/// expression. A type argument named by its part, `size: n`, names a parameter its type declares. Where an argument
/// gives a value parameter, a bare name may also be a variant of the parameter's type, and in a parameter's type a name
/// that names nothing yet binds a value parameter of its function. Each place refuses a name that is none of these as
/// the checker does there today. It reads the types of one file, whose paths name the modules of its side.
/// </summary>
public sealed class TypeNames(ResolverState state, HirFile file)
{
    private readonly ResolverState _state = state;

    private readonly ModuleTable _modules = state.Declarations.Modules(file.Side);

    private const string SizeHelp =
        "A type argument is a type, a size such as `8`, or a constant of an integer type that names a size, as `cells` of `const cells: Int = 64;`. "
        + "A parameter's type alone binds a name it writes first, as `n` of `fn greet(name: String<size: n>)`.";

    private const string UnknownHelp = "This compiler knows the integer leaves and Bool of Floor.ckh, the aliases of the stdlib, String<N>, List<T, N> and the records and data types you declare so far.";

    /// <summary>A type where a value's type stands, as a field's, a result's or a `let`'s.</summary>
    public void Value(HirType type, Scope scope) => Value(type, scope, bind: null);

    /// <summary>
    /// A type where a parameter's type stands, which reads what it is given: a name a value part takes that names nothing
    /// yet binds, as `n` of `String&lt;size: n&gt;`, by what <paramref name="bind"/> declares for it, of the type of the
    /// part, and every later type that names it reads that one. A name that is known keeps its meaning and constrains.
    /// </summary>
    public void Pattern(HirType type, Scope scope, Func<HirNamedType, HirTypeParameter, Symbol> bind) => Value(type, scope, bind);

    /// <summary>A type where a value's type stands, which binds as <paramref name="bind"/> declares where it is given.</summary>
    private void Value(HirType type, Scope scope, Func<HirNamedType, HirTypeParameter, Symbol>? bind) =>
        Named(type, scope, named => Reached(named, scope) ?? Unknown(named), bind);

    /// <summary>A type a guard names, `i32` or `Area` in `where T is i32 or Area`: a type or a trait.</summary>
    public void Guard(HirType type, Scope scope) => Named(type, scope, named =>
        BareTrait(named) ?? Reached(named, scope) ?? _state.Refusals.Refuse(named.Span,
            $"`{named.Name.Text}` is no trait and no type", "Guard with a trait the program or the stdlib declares, or with floor types.",
            ErrorCodes.UnknownType), bind: null);

    /// <summary>A trait, refused by <paramref name="unknown"/> when its name is no trait.</summary>
    public void Trait(HirType type, Scope scope, Func<HirNamedType, UnresolvedSymbol> unknown) =>
        Named(type, scope, named => BareTrait(named) ?? unknown(named), bind: null);

    /// <summary>
    /// The trait a name written bare names, as this file reaches it; a name written through a module names none, since a
    /// module declares no trait.
    /// </summary>
    private Symbol? BareTrait(HirNamedType named)
    {
        if (named.Module is not null)
        {
            return null;
        }

        if (_state.Declarations.Trait(named.Name.Text) is not { } trait)
        {
            return null;
        }

        return _state.Reach(file, named.Span, named.Name, trait);
    }

    /// <summary>
    /// Each type among <paramref name="arguments"/>, which <paramref name="owner"/> takes, where a value's type stands; a
    /// size written as a number names nothing, and one written as a name names a module constant. One named by its part
    /// names a parameter <paramref name="owner"/> declares; one given by its position gives the parameter at it. Where
    /// that parameter is a value parameter, a name may also be a variant of its type, and, where
    /// <paramref name="bind"/> is given, a name that names nothing yet binds.
    /// </summary>
    public void Arguments(IReadOnlyList<HirTypeArgument>? arguments, Symbol owner, Scope scope,
        Func<HirNamedType, HirTypeParameter, Symbol>? bind = null)
    {
        var parameters = Parameters(owner);
        var written = arguments ?? [];
        for (var index = 0; index < written.Count; index++)
        {
            var parameter = parameters?.ElementAtOrDefault(index);
            var named = written[index] is HirPart;
            if (written[index] is HirPart part)
            {
                parameter = Part(part, owner, parameters);
                if (parameter is null)
                {
                    Refused(part);
                    continue;
                }
            }

            HirTypeParameter? valued = null;
            if (parameter?.Type is not null)
            {
                valued = parameter;
            }

            written[index].Given.Accept(new Argument(this, scope, valued, bind, named));
        }
    }

    /// <summary>
    /// Writes the refusal of <paramref name="part"/>, which names no part of its type, into each name its value writes,
    /// a type's or a part's: what a name means there depends on the part, so it is refused with it, and once.
    /// </summary>
    private void Refused(HirPart part)
    {
        var refused = _state.Read(part.Symbol);
        foreach (var node in part.Value.Nodes)
        {
            if (node is HirNamedType named)
            {
                _state.Write(named.Symbol, refused);
            }

            if (node is HirPart inner)
            {
                _state.Write(inner.Symbol, refused);
            }
        }
    }

    /// <summary>
    /// The parameters <paramref name="owner"/> declares, which its arguments give: a record's, a data type's, an
    /// alias's, a newtype's or a trait's, or a function's own; null for any other symbol, which declares none.
    /// </summary>
    private static IReadOnlyList<HirTypeParameter>? Parameters(Symbol owner)
    {
        if (owner is FunctionSymbol function)
        {
            return function.Function.Signature.Generics?.Parameters;
        }

        return SymbolNames.Of(owner)?.Head?.Generics?.Parameters;
    }

    /// <summary>
    /// The parameter among <paramref name="parameters"/>, which <paramref name="owner"/> declares, that
    /// <paramref name="part"/> names; null, refused, when it declares none of that name.
    /// </summary>
    private HirTypeParameter? Part(HirPart part, Symbol owner, IReadOnlyList<HirTypeParameter>? parameters)
    {
        var named = parameters?.FirstOrDefault(parameter => parameter.Name.Text == part.Name.Text);
        if (named is not null)
        {
            _state.Write(part.Symbol, _state.TypeParameter(named));
            return named;
        }

        if (owner is UnresolvedSymbol refused)
        {
            _state.Write(part.Symbol, refused);
            return null;
        }

        var declared = SymbolNames.Of(owner)?.Name.Text;
        var parts = string.Join(", ", (parameters ?? []).Select(parameter => $"`{parameter.Name.Text}`"));
        var help = parts.Length == 0 ? $"`{declared}` declares no part; write it without one." : $"Name one of the parts `{declared}` declares: {parts}.";
        _state.Write(part.Symbol, _state.Refusals.Refuse(part.Span, part.Name, $"`{declared}` declares no part `{part.Name.Text}`", help,
            ErrorCodes.UnknownPart));
        return null;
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
    /// it. Null when it names no type.
    /// </summary>
    private Symbol? Reached(HirNamedType named, Scope scope)
    {
        if (Of(named, scope) is not { } type)
        {
            return null;
        }

        return _state.Reach(file, named.Span, named.Name, type);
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
    /// A type argument or a number of a size it computes: a type, or, when it is a name without type arguments that names
    /// no type, the module constant it names as a size, `cells`, which the scope binds, or `Life::cells`, which its
    /// module declares. Where it gives <paramref name="valued"/>, a value parameter, a bare name may also be a variant of
    /// the parameter's type, as `USD` of `Money&lt;currency: USD&gt;`, which the checker settles by that type, and, where
    /// <paramref name="bind"/> is given and the argument names its <paramref name="part"/>, a bare name that names
    /// nothing yet binds as <paramref name="bind"/> declares it: an argument given by its position binds nothing, as it
    /// bound nothing before parts were written. The types it carries bind as their own parts say. Refused when it is
    /// none of these.
    /// </summary>
    private void TypeOrSize(HirType type, Scope scope, HirTypeParameter? valued, Func<HirNamedType, HirTypeParameter, Symbol>? bind, bool part)
    {
        if (type is not HirNamedType { Arguments: null } named)
        {
            Value(type, scope, bind);
            return;
        }

        if (Of(named, scope) is not null)
        {
            Value(named, scope, bind);
            return;
        }

        var constant = named.Module is { } module
            ? _modules.Constant(module.Text, named.Name.Text)
            : scope.Value(named.Name.Text) as ConstSymbol;
        if (constant is not null)
        {
            _state.Write(named.Symbol, _state.Reach(file, named.Span, named.Name, constant));
            return;
        }

        var binds = bind;
        if (!part)
        {
            binds = null;
        }

        if (valued is not null && named.Module is null && Valued(named, valued, binds) is { } symbol)
        {
            _state.Write(named.Symbol, symbol);
            return;
        }

        var refused = _state.Refusals.Refuse(named.Span, $"`{named.Span.File.Slice(named.Span.Span)}` names no type and no constant",
            SizeHelp, ErrorCodes.UnknownType);
        _state.Write(named.Symbol, refused);
    }

    /// <summary>
    /// What <paramref name="named"/>, a bare name that names no type and no constant, gives <paramref name="valued"/>, a
    /// value parameter: the variants of its name this file reaches, open until the parameter's type settles which, or a
    /// value parameter <paramref name="bind"/> declares for it; null when it is neither.
    /// </summary>
    private Symbol? Valued(HirNamedType named, HirTypeParameter valued, Func<HirNamedType, HirTypeParameter, Symbol>? bind)
    {
        var variants = _state.Reachable(file, _state.Declarations.Variants(named.Name.Text));
        if (variants.Count > 0)
        {
            return new OpenVariantSymbol(variants, null);
        }

        return bind?.Invoke(named, valued);
    }

    /// <summary>
    /// Writes what <paramref name="resolve"/> answers for a named type, and resolves every type it carries where a value's
    /// type stands, binding as <paramref name="bind"/> declares where it is given.
    /// </summary>
    private void Named(HirType type, Scope scope, Func<HirNamedType, Symbol> resolve, Func<HirNamedType, HirTypeParameter, Symbol>? bind) =>
        type.Accept(new Walk(this, scope, resolve, bind));

    private sealed class Walk(TypeNames names, Scope scope, Func<HirNamedType, Symbol> resolve, Func<HirNamedType, HirTypeParameter, Symbol>? bind)
        : IHirTypeVisitor<bool>
    {
        public bool VisitNamed(HirNamedType type)
        {
            var symbol = names._state.Write(type.Symbol, resolve(type));
            names.Arguments(type.Arguments, symbol, scope, bind);
            return true;
        }

        public bool VisitFunction(HirFnType type)
        {
            foreach (var parameter in type.Parameters)
            {
                Value(parameter);
            }

            Value(type.Result);
            return true;
        }

        public bool VisitUnion(HirUnionType type)
        {
            foreach (var side in type.Sides)
            {
                Value(side);
            }

            return true;
        }

        /// <summary>A type inside one, where a value's type stands, which binds as its outer type does.</summary>
        private void Value(HirType type) => names.Value(type, scope, bind);
    }

    private sealed class Argument(TypeNames names, Scope scope, HirTypeParameter? valued, Func<HirNamedType, HirTypeParameter, Symbol>? bind,
        bool part)
        : IHirTypeArgumentVisitor<bool>
    {
        public bool VisitType(HirType type)
        {
            names.TypeOrSize(type, scope, valued, bind, part);
            return true;
        }

        public bool VisitSize(HirSize size) => true;

        /// <summary>Each number of an operation names what a type argument would, a value parameter or a constant where it holds.</summary>
        public bool VisitOperation(HirSizeOperation operation)
        {
            operation.Left.Accept(this);
            operation.Right.Accept(this);
            return true;
        }

        /// <summary>A part names where its value goes, and the value is read in its place, so a part never holds another.</summary>
        public bool VisitPart(HirPart part) =>
            throw new InvalidOperationException($"compiler bug: the part `{part.Name.Text}` holds another part, which the parser never reads");
    }
}
