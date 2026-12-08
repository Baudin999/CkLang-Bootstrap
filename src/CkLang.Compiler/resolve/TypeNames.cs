using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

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
/// gives a value parameter, a name may also be a variant of the parameter's type, bare or through its data type, as
/// `Currency::USD`, and in a parameter's type a name that names nothing yet binds a value parameter of its function.
/// Each place refuses a name that is none of these as the checker does there today. It reads the types of one file,
/// whose paths name the modules of its side.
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
    /// Each type among <paramref name="arguments"/>, which <paramref name="owner"/>, written <paramref name="name"/>,
    /// takes, where a value's type stands; a size written as a number names nothing, and one written as a name names a
    /// module constant. One named by its part names a parameter <paramref name="owner"/> declares; one given by its
    /// position gives the parameter at it. Where that parameter is a value parameter, a name may also be a variant of
    /// its type, and, where the argument names its part and <paramref name="bind"/> is given, a bare name that names
    /// nothing yet binds: an argument given by its position binds nothing, as it bound nothing before parts were
    /// written. The types an argument carries bind as their own parts say.
    /// </summary>
    public void Arguments(Token name, IReadOnlyList<HirTypeArgument>? arguments, Symbol owner, Scope scope,
        Func<HirNamedType, HirTypeParameter, Symbol>? bind = null)
    {
        var parameters = Parameters(owner);
        var written = arguments ?? [];
        for (var index = 0; index < written.Count; index++)
        {
            var parameter = parameters?.ElementAtOrDefault(index);
            Func<HirNamedType, HirTypeParameter, Symbol>? binds = null;
            if (written[index] is HirPart part)
            {
                parameter = Part(name, part, owner, parameters);
                if (parameter is null)
                {
                    Refused(part);
                    continue;
                }

                binds = bind;
            }

            Valued? valued = null;
            if (parameter?.Type is not null)
            {
                valued = new Valued(parameter, binds);
            }

            written[index].Given.Accept(new Argument(this, scope, valued, bind));
        }
    }

    /// <summary>
    /// A value parameter, as `size: Size`, that a type argument gives, and what binds a bare name there that names
    /// nothing yet, or null where none binds.
    /// </summary>
    private sealed record Valued(HirTypeParameter Parameter, Func<HirNamedType, HirTypeParameter, Symbol>? Bind);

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
    /// alias's, a newtype's or a trait's, or a function's own, and those of the type a pattern's case may be, whose
    /// subject settles it; null for any other symbol, which declares none.
    /// </summary>
    private static IReadOnlyList<HirTypeParameter>? Parameters(Symbol owner)
    {
        if (owner is FunctionSymbol function)
        {
            return function.Function.Signature.Generics?.Parameters;
        }

        if (owner is OpenCaseSymbol open)
        {
            return Cased(open);
        }

        return SymbolNames.Of(owner)?.Head?.Generics?.Parameters;
    }

    /// <summary>
    /// The parameters the type among the candidates of <paramref name="open"/> declares, as `size` of `| String&lt;size:
    /// 8&gt;`: a case written with type arguments is a type, one at most, and never a variant; null when none declares
    /// any.
    /// </summary>
    private static IReadOnlyList<HirTypeParameter>? Cased(OpenCaseSymbol open)
    {
        foreach (var candidate in open.Candidates)
        {
            if (Parameters(candidate) is { } parameters)
            {
                return parameters;
            }
        }

        return null;
    }

    /// <summary>
    /// The parameter among <paramref name="parameters"/>, which <paramref name="owner"/>, written
    /// <paramref name="name"/>, declares, that <paramref name="part"/> names; null, refused, when it declares none of
    /// that name.
    /// </summary>
    private HirTypeParameter? Part(Token name, HirPart part, Symbol owner, IReadOnlyList<HirTypeParameter>? parameters)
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

        var declared = name.Text;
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
    /// module declares. Where it gives <paramref name="valued"/>, a value parameter, it may also be a value of the
    /// parameter's type, as <see cref="Given"/> says. The types it carries bind as <paramref name="bind"/> declares, where
    /// it is given. Refused when it is none of these.
    /// </summary>
    private void TypeOrSize(HirType type, Scope scope, Valued? valued, Func<HirNamedType, HirTypeParameter, Symbol>? bind)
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

        if (valued is not null && Given(named, valued, scope) is { } symbol)
        {
            _state.Write(named.Symbol, symbol);
            return;
        }

        var refused = _state.Refusals.Refuse(named.Span, $"`{named.Span.File.Slice(named.Span.Span)}` names no type and no constant",
            SizeHelp, ErrorCodes.UnknownType);
        _state.Write(named.Symbol, refused);
    }

    /// <summary>
    /// What <paramref name="named"/>, a name that names no type and no constant, gives <paramref name="valued"/>, a value
    /// parameter: the variant its data type names, as `Currency::USD`; the variants of a bare name this file reaches,
    /// open until the parameter's type settles which, as `USD`; or a value parameter that what binds there declares for
    /// a bare name; null when it is none of these.
    /// </summary>
    private Symbol? Given(HirNamedType named, Valued valued, Scope scope)
    {
        if (named.Module is { } owner)
        {
            return Qualified(owner, named, scope);
        }

        var variants = _state.Reachable(file, _state.Declarations.Variants(named.Name.Text));
        if (variants.Count > 0)
        {
            return new OpenVariantSymbol(variants, null);
        }

        return valued.Bind?.Invoke(named, valued.Parameter);
    }

    /// <summary>
    /// The variant <paramref name="named"/> names through <paramref name="owner"/>, the data type written before it, as
    /// `USD` of `Currency::USD` or of `Cur::USD`, as this file reaches that type; refused as <see cref="Data"/> and
    /// <see cref="Variant"/> refuse, and null when <paramref name="owner"/> names no data type.
    /// </summary>
    private Symbol? Qualified(Token owner, HirNamedType named, Scope scope)
    {
        if (Of(owner.Text, generic: false, scope) is not { } type)
        {
            return null;
        }

        var reached = _state.Reach(file, named.Span, owner, type);
        var data = Data(reached, named.Span, owner);
        if (data is not DataSymbol union)
        {
            return data;
        }

        return Variant(union, owner.Text, named.Span, named.Name);
    }

    /// <summary>
    /// The data type <paramref name="type"/>, which <paramref name="name"/> written at <paramref name="at"/> names
    /// before a variant, is: itself, or, for an alias, the data type its target is, through every alias on the way, as
    /// `Currency` of `type Cur = Currency`, since an alias is its target. A refusal stays itself. Refused for an alias
    /// whose target is a data type at type arguments, which a variant's path cannot carry; null for any other type, and
    /// for aliases that name each other, which their declarations refuse.
    /// </summary>
    public Symbol? Data(Symbol type, HirSpan at, Token name)
    {
        var seen = new HashSet<Symbol>(ReferenceEqualityComparer.Instance);
        var reached = type;
        while (reached is AliasSymbol alias && seen.Add(alias))
        {
            reached = Target(alias, at, name);
        }

        if (reached is UnresolvedSymbol or DataSymbol)
        {
            return reached;
        }

        return null;
    }

    /// <summary>
    /// The type the target of <paramref name="alias"/> names, read where the alias is declared, as <see cref="Data"/>
    /// follows it; refused when it is a data type at type arguments, as `type Opt = Option&lt;Int&gt;` before `::None`;
    /// null when the target is no named type.
    /// </summary>
    private Symbol? Target(AliasSymbol alias, HirSpan at, Token name)
    {
        if (alias.Alias.Target is not HirNamedType target)
        {
            return null;
        }

        var generic = target.Arguments is not null;
        var named = Chosen(_state.Declarations.Types(target.Name.Text), generic);
        if (target.Module is { } module)
        {
            var side = _state.Declarations.OwnerOf(alias)?.Side ?? file.Side;
            named = Chosen(_state.Declarations.Modules(side).Types(module.Text, target.Name.Text), generic);
        }

        if (generic && named is DataSymbol)
        {
            var written = target.Span.File.Slice(target.Span.Span);
            return _state.Refusals.Refuse(at, name, $"`{name.Text}` is `{written}`, a data type at type arguments, so no variant is named through it",
                $"Name the variant through its data type, as `{written}::…`: a variant's path carries the type arguments it is made at.",
                ErrorCodes.VariantThroughAppliedAlias);
        }

        return named;
    }

    /// <summary>
    /// The variant <paramref name="member"/>, written at <paramref name="at"/>, names of <paramref name="data"/>, which
    /// <paramref name="owner"/> writes before it, as `USD` of `Currency::USD`; refused when the data type declares none
    /// of its name.
    /// </summary>
    public Symbol Variant(DataSymbol data, string owner, HirSpan at, Token member)
    {
        foreach (var variant in data.Variants)
        {
            if (variant.Variant.Head.Name.Text == member.Text)
            {
                return variant;
            }
        }

        return _state.Refusals.Refuse(at, member, $"the data type `{owner}` has no variant `{member.Text}`",
            "Name a variant the data type declares.", ErrorCodes.UnknownType);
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
            names.Arguments(type.Name, type.Arguments, symbol, scope, bind);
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

    private sealed class Argument(TypeNames names, Scope scope, Valued? valued, Func<HirNamedType, HirTypeParameter, Symbol>? bind)
        : IHirTypeArgumentVisitor<bool>
    {
        public bool VisitType(HirType type)
        {
            names.TypeOrSize(type, scope, valued, bind);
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
