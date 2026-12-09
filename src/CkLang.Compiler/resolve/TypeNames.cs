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
/// expression. A type argument named by its part, `size: n`, names a parameter its type declares, or else a field of a
/// trait the type has, which a trait declares as a value parameter of every type that implements it: the traits a
/// type parameter's guard names, the trait a parameter's type names, or the traits a type's impls implement, written
/// through its trait, `Foo::x: n`, where two of them declare one name. Where an argument gives a value parameter, a
/// name may also be a variant of the parameter's type, bare or through its data type, as `Currency::USD`, and in a
/// parameter's type a name that names nothing yet binds a value parameter of its function. A parameter's type that
/// names a trait, as `Foo&lt;bar: b&gt;`, stands for a type parameter of its function the trait guards; a trait stands
/// as no other type.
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
    /// A type that names a trait, bare or with parts, as `Foo&lt;bar: b&gt;`, stands for the type parameter
    /// <paramref name="stand"/> declares for it, whose parts are the trait's fields. It takes no argument by its position:
    /// what `Foo&lt;Point&gt;` means there is not decided.
    /// </summary>
    public void Pattern(HirType type, Scope scope, Func<HirNamedType, HirTypeParameter, Symbol> bind, Func<HirNamedType, TraitSymbol, TypeParameterSymbol> stand)
    {
        if (type is not HirNamedType { Through: [] } named || Of(named, scope) is not null || BareTrait(named) is not TraitSymbol trait)
        {
            Value(type, scope, bind);
            return;
        }

        if ((named.Arguments ?? []).FirstOrDefault(argument => argument is not HirPart) is { } positional)
        {
            var name = trait.Trait.Head.Name.Text;
            var refused = _state.Write(named.Symbol, _state.Refusals.Refuse(positional.Span,
                $"`{name}` stands for the type of the value passed, and takes its fields alone, each by its part",
                $"Name each field of `{name}` by its part, as `{name}<field: n>`; what an argument by its position means there is not decided.",
                ErrorCodes.TraitByPosition));
            Arguments(named.Name, named.Arguments, refused, scope, bind);
            return;
        }

        _state.Write(named.Symbol, trait);
        Arguments(named.Name, named.Arguments, stand(named, trait), scope, bind);
    }

    /// <summary>A type where a value's type stands, which binds as <paramref name="bind"/> declares where it is given.</summary>
    private void Value(HirType type, Scope scope, Func<HirNamedType, HirTypeParameter, Symbol>? bind) =>
        Named(type, scope, named => Reached(named, scope) ?? Standing(named) ?? Unknown(named), bind);

    /// <summary>
    /// The refusal of <paramref name="named"/>, a trait where a value's type stands, other than a parameter's: a value
    /// of a trait would need a table of its methods to call, so a trait is the type of a parameter alone; null when it
    /// names no trait.
    /// </summary>
    private UnresolvedSymbol? Standing(HirNamedType named)
    {
        if (BareTrait(named) is not TraitSymbol trait)
        {
            return null;
        }

        var name = trait.Trait.Head.Name.Text;
        return _state.Refusals.Refuse(named.Span, named.Name, $"`{name}` is a trait, which is the type of a function's parameter alone",
            $"Take the value as a parameter, as in `fn f(x: {name})`, or name a type that implements `{name}`.", ErrorCodes.TraitAsType);
    }

    /// <summary>
    /// The value <paramref name="impl"/> fixes for each field of its trait, `bar: 3`: each names a field the trait
    /// declares, bare, and its value is read as a type argument of that field is, in <paramref name="scope"/>, which holds
    /// the impl's type parameters. An impl whose trait is refused fixes nothing: each field is refused with it.
    /// </summary>
    public void Fixed(HirImpl impl, Scope scope)
    {
        if (impl.Trait is not HirNamedType named)
        {
            return;
        }

        var implemented = _state.Read(named.Symbol);
        foreach (var part in impl.Fields)
        {
            if (implemented is not TraitSymbol trait)
            {
                Refused(part, implemented);
                continue;
            }

            var field = trait.Fields.FirstOrDefault(each => each.Field.Name.Text == part.Name.Text);
            if (field is null || part.Trait is not null)
            {
                var declared = trait.Trait.Head.Name.Text;
                Refused(part, _state.Refusals.Refuse(part.Span, part.Name, $"`{declared}` declares no field `{part.Written}`",
                    $"Fix each field `{declared}` declares by its bare name, as `{part.Name.Text}: …`.", ErrorCodes.UnknownPart));
                continue;
            }

            _state.Write(part.Symbol, field);
            part.Value.Accept(new Argument(this, scope, new Valued(field.Field, null), null));
        }
    }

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
        if (named.Through.Count > 0)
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
                    Refused(part, _state.Read(part.Symbol));
                    Unbound(part, scope, bind);
                    continue;
                }

                binds = Held(part, owner, scope) ?? bind;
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
    /// Writes <paramref name="refused"/>, the refusal of <paramref name="part"/>, which names no part of its type, into
    /// it and each name its value writes, a type's or a part's: what a name means there depends on the part, so it is
    /// refused with it, and once.
    /// </summary>
    private void Refused(HirPart part, Symbol refused)
    {
        if (!_state.Wrote(part.Symbol))
        {
            _state.Write(part.Symbol, refused);
        }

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
    /// How a fresh name <paramref name="part"/> gives binds, where it names a field of a trait that guards
    /// <paramref name="owner"/>, a type parameter of the function: to the value parameter the function holds for that
    /// field, as `b` of `C&lt;bar: b&gt;` names the one `C` holds for `bar`. Null for any other part, whose fresh name
    /// declares a value parameter of its own.
    /// </summary>
    private Func<HirNamedType, HirTypeParameter, Symbol>? Held(HirPart part, Symbol owner, Scope scope)
    {
        if (owner is not TypeParameterSymbol guarded || !_state.Holds(guarded))
        {
            return null;
        }

        if (_state.Read(part.Symbol) is not TraitFieldSymbol field)
        {
            return null;
        }

        return (named, _) =>
        {
            var held = _state.Field(guarded, field, named.Span, named.Name);
            _state.Bind(scope, named.Span, named.Name, held);
            return held;
        };
    }

    /// <summary>
    /// Binds the name <paramref name="part"/>, refused, would have bound where a parameter's type reads it, as `n` of
    /// `FooBar&lt;x: n&gt;`, to its refusal as a value, so a body that reads it stops with the refusal reported once.
    /// </summary>
    private void Unbound(HirPart part, Scope scope, Func<HirNamedType, HirTypeParameter, Symbol>? bind)
    {
        if (bind is null || part.Value is not HirNamedType { Through: [], Arguments: null } named)
        {
            return;
        }

        var text = named.Name.Text;
        if (scope.Type(text) is not null || scope.Value(text) is not null)
        {
            return;
        }

        _state.Bind(scope, named.Span, named.Name, _state.Read(part.Symbol));
    }

    /// <summary>
    /// The parameters <paramref name="owner"/> declares, which its arguments give: a record's, a data type's, an
    /// alias's, a newtype's or a trait's, a function's own or a trait method's own, and those every candidate of a
    /// method a call on a value may reach or of a case a pattern may be agrees on, as <see cref="Agreed"/> says; null
    /// for any other symbol, which declares none.
    /// </summary>
    private IReadOnlyList<HirTypeParameter>? Parameters(Symbol owner)
    {
        if (owner is FunctionSymbol function)
        {
            return function.Function.Signature.Generics?.Parameters;
        }

        if (owner is TraitMethodSymbol method)
        {
            return method.Method.Signature.Generics?.Parameters;
        }

        if (owner is OpenMethodSymbol methods)
        {
            return Agreed(methods.Candidates);
        }

        if (owner is OpenCaseSymbol open)
        {
            return Agreed(open.Candidates);
        }

        return SymbolNames.Of(owner)?.Head?.Generics?.Parameters;
    }

    /// <summary>
    /// The parameters each of <paramref name="candidates"/> that declares any declares, which <see cref="Agrees"/> holds
    /// to be one list: of the trait methods a call on a value may reach, whose impls declare theirs in the same places,
    /// or of the type a pattern's case may be, as `size` of `| String&lt;size: 8&gt;`, one at most, since a case written
    /// with type arguments is never a variant. Null when none declares any.
    /// </summary>
    private IReadOnlyList<HirTypeParameter>? Agreed(IEnumerable<Symbol> candidates)
    {
        var declared = Declared(candidates);
        if (declared.Count == 0)
        {
            return null;
        }

        if (!Agrees(candidates))
        {
            throw new InvalidOperationException(
                "compiler bug: candidates that declare other parameters reach a call's arguments, which the call refuses before they are read");
        }

        return declared[0];
    }

    /// <summary>
    /// Whether every one of <paramref name="candidates"/> that declares parameters declares the same: of one name, one
    /// kind and one place each, so a part or an argument by position means one parameter whichever candidate answers.
    /// </summary>
    public bool Agrees(IEnumerable<Symbol> candidates)
    {
        var declared = Declared(candidates);
        foreach (var parameters in declared.Skip(1))
        {
            if (parameters.Count != declared[0].Count)
            {
                return false;
            }

            for (var place = 0; place < parameters.Count; place++)
            {
                if (!Same(parameters[place], declared[0][place]))
                {
                    return false;
                }
            }
        }

        return true;
    }

    /// <summary>The parameters of each of <paramref name="candidates"/> that declares any, in their order.</summary>
    private List<IReadOnlyList<HirTypeParameter>> Declared(IEnumerable<Symbol> candidates)
    {
        var declared = new List<IReadOnlyList<HirTypeParameter>>();
        foreach (var candidate in candidates)
        {
            if (Parameters(candidate) is { } parameters)
            {
                declared.Add(parameters);
            }
        }

        return declared;
    }

    /// <summary>
    /// Whether <paramref name="one"/> and <paramref name="other"/> are of one name and one kind: a type, or a value of
    /// one type, which each names through every alias on the way, as <see cref="Root"/> follows it, so `n: Size` and
    /// `n: u16` are one kind.
    /// </summary>
    private bool Same(HirTypeParameter one, HirTypeParameter other)
    {
        if (one.Name.Text != other.Name.Text)
        {
            return false;
        }

        if (one.Type is null || other.Type is null)
        {
            return one.Type is null && other.Type is null;
        }

        if (one.Type is not HirNamedType kind || other.Type is not HirNamedType otherKind)
        {
            return false;
        }

        var root = Root(_state.Read(kind.Symbol));
        return root is not null && Equals(root, Root(_state.Read(otherKind.Symbol)));
    }

    /// <summary>
    /// The parameter <paramref name="part"/> names of <paramref name="owner"/>, written <paramref name="name"/>: one of
    /// <paramref name="parameters"/>, which it declares, when the part is written bare, since a type's own part keeps its
    /// bare name; else the field of a trait it has of that name, as <see cref="Field"/> finds it, which a parameter's
    /// type reads and any other type sets. Null, refused, when it is none of these.
    /// </summary>
    private HirTypeParameter? Part(Token name, HirPart part, Symbol owner, IReadOnlyList<HirTypeParameter>? parameters)
    {
        var named = parameters?.FirstOrDefault(parameter => parameter.Name.Text == part.Name.Text);
        if (named is not null && part.Trait is null)
        {
            _state.Write(part.Symbol, _state.TypeParameter(named));
            return named;
        }

        if (owner is UnresolvedSymbol refused)
        {
            _state.Write(part.Symbol, refused);
            return null;
        }

        if (Field(name, part, owner, parameters) is not { } field)
        {
            return null;
        }

        _state.Write(part.Symbol, field);
        return field.Field;
    }

    /// <summary>
    /// The field <paramref name="part"/> names among the traits <paramref name="owner"/>, written <paramref name="name"/>,
    /// has, as <see cref="Traits"/> lists them, through the trait it is written through when it names one. Null, refused,
    /// when none of them declares one of its name, and when two of them do and it is written bare: each is written through
    /// its trait, as a variant is through its type.
    /// </summary>
    private TraitFieldSymbol? Field(Token name, HirPart part, Symbol owner, IReadOnlyList<HirTypeParameter>? parameters)
    {
        var traits = Traits(owner);
        if (part.Trait is { } through)
        {
            traits = [.. traits.Where(trait => trait.Trait.Head.Name.Text == through.Text)];
        }

        var fields = traits.SelectMany(trait => trait.Fields).Where(field => field.Field.Name.Text == part.Name.Text).ToList();
        if (fields is [var only])
        {
            return only;
        }

        var declared = name.Text;
        if (fields.Count > 1)
        {
            var sharing = string.Join(" and ", fields.Select(field => $"`{field.Trait.Head.Name.Text}`"));
            _state.Write(part.Symbol, _state.Refusals.Refuse(part.Span, part.Name, $"`{declared}` has the field `{part.Name.Text}` of {sharing}",
                $"Write it through its trait, as `{Syntax.Path(fields[0].Trait.Head.Name.Text, part.Name.Text)}: …`.", ErrorCodes.SharedPart));
            return null;
        }

        var named = new List<string>();
        if (part.Trait is null)
        {
            named.AddRange((parameters ?? []).Select(parameter => parameter.Name.Text));
        }

        named.AddRange(traits.SelectMany(trait => trait.Fields).Select(field => field.Field.Name.Text));
        var parts = string.Join(", ", named.Distinct().Select(each => $"`{each}`"));
        var help = parts.Length == 0 ? $"`{declared}` declares no part; write it without one." : $"Name one of the parts `{declared}` declares: {parts}.";
        _state.Write(part.Symbol, _state.Refusals.Refuse(part.Span, part.Name, $"`{declared}` declares no part `{part.Written}`", help,
            ErrorCodes.UnknownPart));
        return null;
    }

    /// <summary>
    /// The traits whose fields <paramref name="owner"/> has as parts: a trait's own, the traits a type parameter's guard
    /// names, and for any other type the traits of one type parameter its impls implement at it, as this file sees them,
    /// whichever alias names it.
    /// </summary>
    private IReadOnlyList<TraitSymbol> Traits(Symbol owner)
    {
        if (owner is TraitSymbol trait)
        {
            return [trait];
        }

        if (owner is TypeParameterSymbol parameter)
        {
            return _state.Traits(parameter);
        }

        var type = Root(owner);
        var traits = new List<TraitSymbol>();
        foreach (var impl in _state.Declarations.Impls(file.Side))
        {
            if (!_state.ReadHead(impl))
            {
                continue;
            }

            if (impl.Trait is not HirNamedType { Arguments: [HirNamedType at] } head || _state.Read(head.Symbol) is not TraitSymbol implemented)
            {
                continue;
            }

            if (type is not null && Root(_state.Read(at.Symbol)) == type && !traits.Contains(implemented))
            {
                traits.Add(implemented);
            }
        }

        return traits;
    }

    /// <summary>
    /// The type <paramref name="named"/> names where a value's type stands, or null: a type parameter when it writes no
    /// type arguments, else the stdlib's or the program's type of its name and arity.
    /// </summary>
    public Symbol? Of(HirNamedType named, Scope scope)
    {
        if (named.Through.Count == 0 && named.Arguments is { } parts && parts.All(argument => argument is HirPart) && scope.Type(named.Name.Text) is { } parameter)
        {
            return parameter;
        }

        var generic = named.Arguments is not null;
        if (named.Through.Count == 0)
        {
            return Of(named.Name.Text, generic, scope);
        }

        if (Module(named) is not { } module)
        {
            return null;
        }

        return Of(module.Name, named.Name.Text, generic);
    }

    /// <summary>
    /// The module the names <paramref name="named"/> is written through name, `Todo` of `Todo::Task` or
    /// `Game::Net::Socket` of `Game::Net::Socket::Conn`, its first as <see cref="ModuleTable.First"/> finds it from this
    /// file; null when they name no module.
    /// </summary>
    private ModuleSymbol? Module(HirNamedType named)
    {
        var node = _modules.First(file, named.Through[0].Text);
        foreach (var name in named.Through.Skip(1))
        {
            if (node is null)
            {
                return null;
            }

            node = _modules.Inside(node, name.Text);
        }

        return node as ModuleSymbol;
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

        if (Constant(named, scope) is { } constant)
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
    /// The constant <paramref name="named"/> names as a size: `cells`, which the scope binds, or `Life::cells`, which the
    /// module it is written through declares; null when it names none.
    /// </summary>
    private ConstSymbol? Constant(HirNamedType named, Scope scope)
    {
        if (named.Through.Count == 0)
        {
            return scope.Value(named.Name.Text) as ConstSymbol;
        }

        if (Module(named) is not { } module)
        {
            return null;
        }

        return _modules.Constant(module.Name, named.Name.Text);
    }

    /// <summary>
    /// What <paramref name="named"/>, a name that names no type and no constant, gives <paramref name="valued"/>, a value
    /// parameter: the variant its data type names, as `Currency::USD`; the variants of a bare name this file reaches,
    /// open until the parameter's type settles which, as `USD`; or a value parameter that what binds there declares for
    /// a bare name; null when it is none of these.
    /// </summary>
    private Symbol? Given(HirNamedType named, Valued valued, Scope scope)
    {
        if (named.Through is [var owner])
        {
            return Qualified(owner, named, scope);
        }

        if (named.Through.Count > 0)
        {
            return null;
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
        var data = Data(reached);
        if (data is not DataSymbol union)
        {
            return data;
        }

        return Variant(union, owner.Text, named.Span, named.Name);
    }

    /// <summary>
    /// The data type <paramref name="type"/>, a type a name before a variant reaches, is: itself, or, for an alias, the
    /// data type its target names, at its type arguments too, through every alias on the way, as `Currency` of
    /// `type Cur = Currency` or `Option` of `type Opt = Option&lt;Int&gt;`, since an alias is its target. A refusal stays
    /// itself. Null for any other type, and for aliases that name each other, which their declarations refuse.
    /// </summary>
    public Symbol? Data(Symbol type)
    {
        var reached = Root(type);
        if (reached is UnresolvedSymbol or DataSymbol)
        {
            return reached;
        }

        return null;
    }

    /// <summary>
    /// The type <paramref name="type"/> ends at through every alias on the way, as `List` of `String`, since an alias is
    /// its target; null for aliases that name each other, which their declarations refuse, and for one whose target is no
    /// named type.
    /// </summary>
    private Symbol? Root(Symbol? type)
    {
        var seen = new HashSet<Symbol>(ReferenceEqualityComparer.Instance);
        var reached = type;
        while (reached is AliasSymbol alias)
        {
            if (!seen.Add(alias))
            {
                return null;
            }

            reached = _state.Target(alias.Alias);
        }

        return reached;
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
