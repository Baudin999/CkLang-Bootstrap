using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Turns a written type into a checked one, by the symbol the resolver wrote for its name: a declared record or data
/// type, a scalar or an alias the stdlib declares, or `List&lt;T, size: N&gt;` when the stdlib declares it, and
/// `String&lt;size: N&gt;`, its name for `List&lt;byte, size: N&gt;`. An alias is transparent: `Int` is the `i64` leaf,
/// printed as `Int as i64`. A generic record or data type at type arguments, `Pair&lt;Int, Bool&gt;` or
/// `Option&lt;Int&gt;`, is a type of its own, made once per instantiation the first time it is named; inside it a type
/// parameter names its argument. An instance at a type parameter, `Option&lt;T&gt;` in a generic function, is made the
/// same way, and each specialisation names its concrete instance through <see cref="Instanced"/>, so it is never laid
/// out itself. `Fn(Int) -&gt; Bool`, the type of a lambda, is a function parameter's type alone. A type parameter names
/// what the resolver of the place it is read binds its declaration to. A size that names a module constant, `cells` of
/// `List&lt;Bool, size: cells&gt;`, is the number the constant holds, as <see cref="Constants"/> reads it, so the type
/// is the one the number writes.
/// </summary>
public sealed class TypeResolver
{
    private const string TypeArgumentWord = "type argument";

    private const string UnknownHelp =
        "This compiler knows the integer leaves and Bool of Floor.ckh, the aliases of the stdlib, String<size: N>, List<T, size: N> and the records and data types you declare so far.";

    private readonly StdlibTypes _stdlib;
    private readonly HirPhase _phase;
    private readonly ErrorSink _sink;

    /// <summary>The module constants, which give the number of a size that names one.</summary>
    private readonly Constants _constants;

    /// <summary>The impls of the stdlib and the program, through which a type sets a field of a trait.</summary>
    private readonly TraitRoster _roster;

    /// <summary>
    /// Whether it reads where a parameter's type stands: a part that names a field of a trait is read there, as
    /// <see cref="Reads"/> says, and set anywhere else.
    /// </summary>
    private readonly bool _reading;

    /// <summary>What each type parameter declaration in scope here names: a type parameter, or the type argument it takes.</summary>
    private readonly IReadOnlyDictionary<HirNode, CkType> _bound;

    /// <summary>Each alias and distinct type whose target is being resolved, so one that names itself is refused.</summary>
    private readonly HashSet<HirItem> _expanding;
    private readonly List<ICheckedValueType> _instances;
    private readonly Dictionary<CkType, ICheckedValueType?> _instanced;
    private readonly Dictionary<string, CkType> _making;

    /// <summary>
    /// The instance whose type arguments this resolver binds its type parameters to, and where the program makes it: a
    /// union that names one type on two sides here is that instance's to answer for; null outside an instance.
    /// </summary>
    private readonly Instantiation? _instantiation;

    /// <summary>
    /// The resolver of the program's types against the stdlib's, which writes each function's type parameters with
    /// <paramref name="phase"/>, reads the number of a size that names a constant from <paramref name="constants"/>, sets a field of a trait
    /// through the impls of <paramref name="roster"/> and reports each refusal into <paramref name="sink"/>.
    /// </summary>
    public TypeResolver(StdlibTypes stdlib, HirPhase phase, Constants constants, TraitRoster roster, ErrorSink sink)
        : this(stdlib, phase, constants, roster, sink, new Dictionary<HirNode, CkType>(), new HashSet<HirItem>(ReferenceEqualityComparer.Instance),
            [], [], new(StringComparer.Ordinal), null, reading: false)
    {
    }

    /// <summary>
    /// The resolver of a project's check, with <paramref name="phase"/>, <paramref name="constants"/>,
    /// <paramref name="roster"/> and <paramref name="sink"/>, its own, which holds every record and data type this one,
    /// the stdlib's, made: the project makes its own beside them, and the stdlib's stays as it is.
    /// </summary>
    public TypeResolver Extend(HirPhase phase, Constants constants, TraitRoster roster, ErrorSink sink)
    {
        if (_bound.Count > 0 || _instantiation is not null)
        {
            throw new InvalidOperationException("a project's check extends the stdlib's root resolver, which binds no type parameter");
        }

        return new TypeResolver(_stdlib, phase, constants, roster, sink, new Dictionary<HirNode, CkType>(),
            new HashSet<HirItem>(ReferenceEqualityComparer.Instance), [.. _instances], new(_instanced), new(_making, StringComparer.Ordinal),
            null, reading: false);
    }

    private TypeResolver(StdlibTypes stdlib, HirPhase phase, Constants constants, TraitRoster roster, ErrorSink sink, IReadOnlyDictionary<HirNode, CkType> bound,
        HashSet<HirItem> expanding, List<ICheckedValueType> instances, Dictionary<CkType, ICheckedValueType?> instanced, Dictionary<string, CkType> making,
        Instantiation? instantiation, bool reading)
    {
        _stdlib = stdlib;
        _phase = phase;
        _constants = constants;
        _roster = roster;
        _reading = reading;
        _sink = sink;
        _bound = bound;
        _expanding = expanding;
        _instances = instances;
        _instanced = instanced;
        _making = making;
        _instantiation = instantiation;
    }

    /// <summary>
    /// Every record and data type made so far at concrete types, in the order they were made: each one that declares no
    /// type parameters where it is declared, and each instance of a generic one the first time it is named. An instance
    /// at a type parameter is not among them: only its specialisations are laid out.
    /// </summary>
    public IReadOnlyList<ICheckedValueType> Instances => _instances;

    public StdlibTypes Stdlib => _stdlib;

    public CkType Resolve(HirType type) => type switch
    {
        HirNamedType named => Named(named),
        HirUnionType union => Union(union),
        _ => throw Refuse.At(_sink, type.Span, $"`{Spans.Text(type.Span)}` is the type of a lambda, which is passed straight into a call and never stored",
            "Only a parameter, of a function or of a lambda, has a type `Fn(…) -> …`; pass the lambda to it, as in `count(n => n > 2, xs)`.", ErrorCodes.FnStored),
    };

    /// <summary>
    /// `Int or NoPath`: the union of its sides, each resolved in turn, a union among them flattened into its own. A side
    /// may hold a type parameter, as `T or CollectionFull`, and each instance resolves the union again at its types.
    /// A union names each type once, as a data type names each variant once: one that names a type twice is refused
    /// where it is written, or, when a side that names a type parameter brings it, at the instance whose type argument
    /// does, as `T or NoPath` is where T is `NoPath`. The two sides are never collapsed into one.
    /// </summary>
    private UnionType Union(HirUnionType union)
    {
        var sides = new List<(HirType Written, CkType Side)>();
        foreach (var written in union.Sides)
        {
            sides.Add((written, Resolve(written)));
            if (UnionType.Of(sides.Select(each => each.Side), out var twice) is null)
            {
                throw Twice(union, sides, twice!);
            }
        }

        return UnionType.Of(sides.Select(each => each.Side), out _)!;
    }

    /// <summary>
    /// The refusal of <paramref name="union"/>, whose <paramref name="sides"/> name <paramref name="twice"/> twice: at
    /// the instance that makes it when a side that names a type parameter brings it, else where the union is written.
    /// </summary>
    private ReportedRefusal Twice(HirUnionType union, IReadOnlyList<(HirType Written, CkType Side)> sides, CkType twice)
    {
        var bringing = sides.Where(each => Brings(each.Side, twice));
        if (_instantiation is { } instance && bringing.Any(each => NamesTypeParameter(each.Written)))
        {
            return Refuse.At(_sink, instance.At,
                $"this makes {instance.Name()}, where the union `{Spans.Text(union.Span)}` names `{twice}` twice, and a union is the set of its sides",
                "A union over a type parameter is a data type with one variant per side at each instance, so no instance gives two of its sides one type.",
                ErrorCodes.SideTwice);
        }

        return Refuse.At(_sink, sides[^1].Written.Span, $"the union `{Spans.Text(union.Span)}` names `{twice}` twice, and a union is the set of its sides",
            "Name each side once; an alias is the type it names, and a union inside a union adds its sides.", ErrorCodes.SideTwice);
    }

    /// <summary>Whether <paramref name="side"/> brings <paramref name="type"/> into a union: it is the type, or a union that has it as a side.</summary>
    private static bool Brings(CkType side, CkType type)
    {
        if (side is UnionType inner)
        {
            return inner.Sides.Contains(type);
        }

        return side == type;
    }

    /// <summary>Whether <paramref name="written"/> names a type parameter anywhere in it.</summary>
    private static bool NamesTypeParameter(HirType written) =>
        written.Nodes.OfType<HirNamedType>().Any(named => Refuse.Resolved(named.Symbol.Value) is TypeParameterSymbol);

    /// <summary>
    /// Resolves again each type that <paramref name="written"/>, nodes of <paramref name="fn"/>, hold and an instance
    /// makes again, at <paramref name="instance"/>, the types of one instance of it, which the program makes at
    /// <paramref name="at"/> and a refusal names <paramref name="name"/>: a union that names one type twice there, and a
    /// size whose subtraction falls below zero or whose number its type does not hold there, are refused at
    /// <paramref name="at"/>. A parameter's type is resolved as <see cref="ResolveParameter"/> resolves it, and any other
    /// type as <see cref="Resolve"/> does.
    /// </summary>
    public void Instantiate(HirFn fn, Substitution instance, IEnumerable<HirNode> written, HirSpan at, Func<string> name)
    {
        var nodes = written.SelectMany(node => node.Nodes).ToList();
        var parameters = new HashSet<HirNode>(ReferenceEqualityComparer.Instance);
        var parameterTypes = new List<HirType>();
        foreach (var parameter in nodes.OfType<HirParameter>())
        {
            if (parameter.Type is not { } type)
            {
                continue;
            }

            var inside = type.Nodes.ToList();
            parameters.UnionWith(inside);
            if (inside.OfType<HirType>().Any(MadeAgain))
            {
                parameterTypes.Add(type);
            }
        }

        var types = new List<HirType>();
        foreach (var type in nodes.OfType<HirType>())
        {
            if (!parameters.Contains(type) && MadeAgain(type))
            {
                types.Add(type);
            }
        }

        if (parameterTypes.Count == 0 && types.Count == 0)
        {
            return;
        }

        var resolver = Binding(Within(fn).Narrowed(instance)._bound, new(at, name));
        foreach (var type in parameterTypes)
        {
            resolver.ResolveParameter(type);
        }

        foreach (var type in types)
        {
            resolver.Resolve(type);
        }
    }

    /// <summary>
    /// <see cref="Instantiate(HirFn, Substitution, IEnumerable{HirNode}, HirSpan, Func{string})"/> for the instance of
    /// <paramref name="fn"/> at <paramref name="types"/>, which a refusal names as <see cref="Named"/> does.
    /// </summary>
    public void Instantiate(HirFn fn, IReadOnlyList<CkType?> types, IEnumerable<HirNode> written, HirSpan at) =>
        Instantiate(fn, Substitution.At(fn, types), written, at, () => Named(fn, types));

    /// <summary>The instance of <paramref name="fn"/> at <paramref name="types"/> as a refusal names it: `f` at `T, U`.</summary>
    public static string Named(HirFn fn, IReadOnlyList<CkType?> types) => $"`{fn.Name.Text}` at `{string.Join(", ", types.OfType<CkType>())}`";

    /// <summary>
    /// Holds the type of each of <paramref name="typed"/>, expressions of the body of <paramref name="fn"/> with the
    /// types the checker gave them, at <paramref name="types"/>, the types of one instance of it, which the program
    /// makes at <paramref name="at"/> and a refusal names as <see cref="Named"/> does: one whose size there is a number
    /// its type does not hold, as `x * x` of a `Decimal&lt;places: 40000&gt;` takes 80000 places, is refused at
    /// <paramref name="at"/>.
    /// </summary>
    public void RequireSizes(IEnumerable<(HirNode Expression, CkType Type)> typed, HirFn fn, IReadOnlyList<CkType?> types, HirSpan at)
    {
        var instance = Substitution.At(fn, types);
        var resolver = Binding(_bound, new(at, () => Named(fn, types)));
        foreach (var (expression, type) in typed)
        {
            if (Substitution.Computed(type.Accept(instance)).FirstOrDefault(size => size.Outside) is { } refused)
            {
                throw resolver.Outside(expression, refused);
            }
        }
    }

    /// <summary>
    /// Whether an instance makes <paramref name="written"/> again: a union, a type that computes a size or sets a field
    /// of a trait, or an instance of a generic record or data type, of an alias or of a newtype, each of which may hold
    /// any of them.
    /// </summary>
    private static bool MadeAgain(HirType written)
    {
        if (written is HirUnionType)
        {
            return true;
        }

        if (written is not HirNamedType { Arguments: { } arguments } named)
        {
            return false;
        }

        if (arguments.Any(argument => argument.Given is HirSizeOperation || Field(argument) is not null))
        {
            return true;
        }

        var symbol = Refuse.Resolved(named.Symbol.Value);
        return symbol is AliasSymbol or DistinctSymbol || ValueType(symbol) is not null;
    }

    /// <summary>
    /// The type <paramref name="named"/> names by the symbol the resolver wrote for it, of its arity: a parameter's type
    /// that names a trait is the type parameter it stands for. A part that names a field of a trait is no part of the
    /// type's own: where a parameter's type stands, which this resolver reads, the type reads it, as
    /// <see cref="Reads"/> says; anywhere else it sets it, as <see cref="Set"/> says.
    /// </summary>
    private CkType Named(HirNamedType named)
    {
        if (Refuse.Resolved(named.Symbol.Value) is TraitSymbol trait)
        {
            return _bound.GetValueOrDefault(named) ?? throw new InvalidOperationException(
                $"compiler bug: the trait `{trait.Trait.Head.Name.Text}` stands where a type is resolved, which the resolver refuses but in a parameter's type");
        }

        List<HirTypeArgument>? own = [.. (named.Arguments ?? []).Where(argument => Field(argument) is null)];
        if (own.Count == 0)
        {
            own = null;
        }

        var type = Named(named.Symbol.Value, own, named.Span);
        if (!_reading)
        {
            foreach (var part in (named.Arguments ?? []).OfType<HirPart>())
            {
                if (Field(part) is { } field)
                {
                    type = Set(type, named, part, field);
                }
            }
        }

        if (named.Through.Count == 0)
        {
            return type;
        }

        return type with { Through = Syntax.Path([.. named.Through.Select(name => name.Text)]) };
    }

    /// <summary>The field of a trait <paramref name="argument"/> names, a part, or null for any other argument.</summary>
    private static TraitFieldSymbol? Field(HirTypeArgument argument) => argument is HirPart part ? Refuse.Resolved(part.Symbol.Value) as TraitFieldSymbol : null;

    /// <summary>
    /// <paramref name="type"/> with <paramref name="field"/>, which <paramref name="part"/> names, set to the value the
    /// part gives, as `C&lt;size: n&gt;` of a result: of a type parameter, which a trait of it declares the field of,
    /// the type its instance makes, a <see cref="FieldSetType"/>; of any other type, the type the impl of the trait at
    /// it names with the field at that value, as `List&lt;Int, size: 8&gt;` with `size` set to 2 is `List&lt;Int, size:
    /// 2&gt;`. A type with no impl of the trait is refused, and so is one whose impl fixes the field at another value
    /// than a value parameter of its own, at the instance that makes it, or where it is written.
    /// </summary>
    private CkType Set(CkType type, HirNamedType named, HirPart part, TraitFieldSymbol field)
    {
        var trait = field.Trait;
        var value = Given(trait.Head.Name.Text, field.Field, part.Value);
        if (type is ErrorType)
        {
            return type;
        }

        if (type is TypeParameter)
        {
            return new FieldSetType(type, trait, field.Field, part.Written, value, _roster);
        }

        if (_roster.Set(trait, type, field.Field, value) is { } set)
        {
            return set;
        }

        var name = trait.Head.Name.Text;
        var setting = $"{type} with `{part.Written}` set to {value}";
        if (_roster.Field(trait, type, field.Field) is not { } held)
        {
            throw Refused(named, $"{setting}, and {type} has no impl of `{name}`",
                $"Set the field of a type that implements `{name}`, or implement it for {type}.", ErrorCodes.FieldOfNoImpl);
        }

        throw Refused(named, $"{setting}, and the impl of `{name}` at {type} fixes it at {held}",
            $"A field takes another value only where its impl fixes it at a value parameter of its own, as `size: n` of `impl Collection<List<E, size: n>>`.",
            ErrorCodes.FieldFixed);
    }

    /// <summary>
    /// Each field of a trait that <paramref name="fn"/>, the function this resolver is within, reads, each once: the value
    /// parameter it holds for each field of a trait that guards one of its type parameters, then each part of its
    /// parameters' types that names a field and gives a value other than one of those, as `bar: 3` of
    /// `Foo&lt;bar: 3&gt;`, which constrains, or `b` of `Box&lt;bar: b&gt;`, which binds a value parameter of its own on
    /// a type that is no type parameter. A part that names the value parameter a type parameter holds, as `b` of
    /// `C&lt;bar: b&gt;` where `C is Foo`, names that read.
    /// </summary>
    public IReadOnlyList<FieldRead> Reads(HirFn fn)
    {
        var reads = new List<FieldRead>();
        foreach (var held in TypeParameters(fn))
        {
            if (held.FieldOf is not { } guarded)
            {
                continue;
            }

            var field = (TraitFieldSymbol)Refuse.Resolved(held.Binds!.Symbol.Value);
            reads.Add(new FieldRead(_bound[guarded], field.Trait, field.Field, _bound[held], held.Span));
        }

        var reading = Reading();
        var written = fn.Signature.Parameters.Parameters.SelectMany(parameter => parameter.Type.Nodes).OfType<HirNamedType>();
        foreach (var named in written)
        {
            foreach (var part in (named.Arguments ?? []).OfType<HirPart>())
            {
                if (Field(part) is not { } field || NamesHeld(part))
                {
                    continue;
                }

                var value = Given(field.Trait.Head.Name.Text, field.Field, part.Value);
                reads.Add(new FieldRead(reading.Resolve(named), field.Trait, field.Field, value, part.Span));
            }
        }

        return reads;
    }

    /// <summary>Whether <paramref name="part"/> gives the value parameter a type parameter of its function holds for a field.</summary>
    private static bool NamesHeld(HirPart part) =>
        part.Value is HirNamedType { Symbol.Value: TypeParameterSymbol { Declaration: HirTypeParameter { FieldOf: not null } } };

    /// <summary>
    /// The value each field of <paramref name="trait"/> takes where <paramref name="impl"/> fixes it, in the order the
    /// trait declares them, read with the impl's type parameters: each field is fixed once.
    /// </summary>
    public IReadOnlyList<CkType> Fixed(HirImpl impl, HirTrait trait)
    {
        var values = new List<CkType>();
        foreach (var field in trait.Fields)
        {
            var given = impl.Fields.Where(part => part.Symbol.Value is TraitFieldSymbol named && named.Field == field).ToList();
            if (given.Count == 0)
            {
                throw Refuse.At(_sink, impl.Trait.Span, $"`{impl.Written}` fixes no value for the field `{field.Name.Text}`, which `{trait.Head.Name.Text}` declares",
                    $"Fix it in the impl's body, as `{field.Name.Text}: …`; a trait has no run-time values, so each impl fixes each of its fields.",
                    ErrorCodes.FieldNotFixed);
            }

            if (given.Count > 1)
            {
                throw Refuse.At(_sink, given[1].Span, given[1].Name, $"`{impl.Written}` fixes the field `{field.Name.Text}` twice",
                    "Fix each field once.", ErrorCodes.PartTwice);
            }

            values.Add(Given(trait.Head.Name.Text, field, given[0].Value));
        }

        return values;
    }

    /// <summary>
    /// Refuses each field of <paramref name="trait"/> whose value is of a type whose values are not known when compiling:
    /// a field is a value parameter of the type that implements the trait.
    /// </summary>
    public void Fields(HirTrait trait)
    {
        foreach (var field in trait.Fields)
        {
            ValueOf(trait.Head.Name.Text, field);
        }
    }

    /// <summary>
    /// What <paramref name="argument"/> stands for as <paramref name="owner"/>'s <paramref name="parameter"/>, held to
    /// its kind first, as one of a type's arguments is.
    /// </summary>
    private CkType Given(string owner, HirTypeParameter parameter, HirTypeArgument argument) =>
        Argument(owner, parameter, OfKind(owner, parameter, argument));

    /// <summary>
    /// Holds the default each of <paramref name="head"/>'s parameters gives to that parameter's kind, where the head is
    /// declared, as an argument written for it is held: a default no type uses is checked all the same.
    /// </summary>
    public void Defaults(HirTypeHead<HirTypeParameter> head)
    {
        foreach (var parameter in head.Generics?.Parameters ?? [])
        {
            if (parameter.Default is { } fallback)
            {
                Given(head.Name.Text, parameter, fallback);
            }
        }
    }

    /// <summary>
    /// The type <paramref name="segment"/>, the first name of a variant's path, names with its type arguments, as
    /// `Option&lt;Int&gt;` of `Option&lt;Int&gt;::None`.
    /// </summary>
    public CkType Resolve(HirPathSegment segment) => Named(segment.Symbol.Value, segment.Arguments, segment.Span);

    /// <summary>The type <paramref name="settled"/> names, written with <paramref name="arguments"/> at <paramref name="at"/>.</summary>
    private CkType Named(Symbol settled, IReadOnlyList<HirTypeArgument>? arguments, HirSpan at)
    {
        var symbol = Refuse.Resolved(settled);
        var bare = arguments is null;
        if (symbol is TypeParameterSymbol parameter && bare && _bound.TryGetValue(parameter.Declaration, out var bound))
        {
            if (bound is TypeParameter { Value: not null } or ValueArgument)
            {
                throw Refuse.At(_sink, at,
                    $"`{parameter.Name.Text}` is a value parameter, which stands for a number, and a type is wanted here",
                    $"Write `{parameter.Name.Text}` where a type takes a number, as in `Decimal<places: {parameter.Name.Text}>`, and a type here.",
                    ErrorCodes.ValueAsType);
            }

            return bound;
        }

        if (bare && Bare(symbol) is { } type)
        {
            return type;
        }

        if (symbol is DistinctSymbol { Distinct: { Head.Generics: { } parameters } distinct })
        {
            var values = Values(distinct.Name.Text, parameters.Parameters, arguments ?? [], at);
            var making = Making(at, () => $"`{DataType.Applied(distinct.Name.Text, parameters.Parameters, values)}`");
            return Binding(_bound, making).Distinct(distinct, values);
        }

        if (symbol is AliasSymbol { Alias: { Head.Generics: { } declares } alias })
        {
            return Expand(alias, declares.Parameters, arguments ?? [], at);
        }

        if (ValueType(symbol) is { Head.Generics: not null } generic)
        {
            var given = Arguments(at, generic, arguments ?? []);
            var instance = generic.Instance(given);
            var declared = generic.Head.Name.Text;
            if (_making.TryGetValue(declared, out var making) && making != instance)
            {
                throw Refuse.At(_sink, at,
                    $"`{Spans.Text(at)}` names `{declared}` inside `{making}` at other type arguments, so each instance holds a new one and they never end",
                    "A record or a data type cannot contain itself, at any type arguments, directly or through another type or a list.",
                    ErrorCodes.HoldsItself);
            }

            return Instance(generic, given, at);
        }

        if (symbol is NewtypeSymbol { Newtype.Head.Name.Text: ListType.ListName } && _stdlib.Newtype(ListType.ListName) is not null)
        {
            return ResolveList(at, arguments ?? []);
        }

        if (symbol is ConstSymbol constant)
        {
            var name = constant.Const.Name.Text;
            throw Refuse.At(_sink, at, $"`{Spans.Text(at)}` is a constant, which stands for a number, and a type is wanted here",
                $"Write `{name}` where a type takes a number, as in `List<Int, {name}>`, and a type here.", ErrorCodes.ValueAsType);
        }

        throw Unknown(at);
    }

    /// <summary>
    /// The type a name written without type arguments names: a declared record or a data type without type parameters, a
    /// loaded Floor leaf, an alias expanded, or a distinct type over its representation; else null.
    /// </summary>
    private CkType? Bare(Symbol symbol)
    {
        if (ValueType(symbol) is { Head.Generics: null } declared)
        {
            return declared.Instance([]);
        }

        if (symbol is LeafSymbol leaf)
        {
            return _stdlib.Leaf(leaf.Leaf.Name.Text);
        }

        if (symbol is AliasSymbol { Alias: { Head.Generics: null } alias })
        {
            return Expand(alias);
        }

        if (symbol is DistinctSymbol { Distinct: { Head.Generics: null } distinct })
        {
            return Distinct(distinct, []);
        }

        return null;
    }

    /// <summary>
    /// The type <paramref name="declared"/>, an alias or a distinct type a program declares, names, so its declaration
    /// is refused where it is written though no type names it. An alias of value parameters names a type at the numbers
    /// each use gives it, so only its parameters are checked here.
    /// </summary>
    public void Declared(HirItem declared)
    {
        switch (declared)
        {
            case HirAlias { Head.Generics: { } parameters } alias:
                Parameters(alias, parameters.Parameters);
                break;
            case HirAlias alias:
                Expand(alias);
                break;
            case HirDistinct distinct:
                Declared(distinct);
                break;
            default:
                throw new InvalidOperationException($"compiler bug: `{Spans.Text(declared.Span)}` declares no alias and no distinct type");
        }
    }

    /// <summary>
    /// The type <paramref name="listed"/>, a type parameter a variant lists, names here: the type argument of its data
    /// type's instance.
    /// </summary>
    public CkType Parameter(HirVariantParameter listed)
    {
        if (Refuse.Resolved(listed.Symbol.Value) is TypeParameterSymbol parameter && _bound.TryGetValue(parameter.Declaration, out var bound))
        {
            return bound;
        }

        throw Refuse.At(_sink, listed.Span, listed.Name, $"the type `{listed.Name.Text}` is not known here", UnknownHelp, ErrorCodes.UnknownType);
    }

    /// <summary>A type a `let` or a record field stores, which must carry every list's capacity.</summary>
    public CkType ResolveStored(HirType type) => Stored(Resolve(type), type.Span);

    /// <summary><paramref name="resolved"/>, written at <paramref name="at"/>, which a place stores, so it must carry every list's capacity.</summary>
    private CkType Stored(CkType resolved, HirSpan at)
    {
        if (!SizedTypes.Includes(resolved))
        {
            throw Refuse.At(_sink, at, $"`{resolved}` has no capacity, so it cannot be stored", "Write the most elements it may hold, as in `List<Int, size: 8>`.", ErrorCodes.NoCapacity);
        }

        return resolved;
    }

    /// <summary>
    /// The type a case of a match names, `i32`, `Shape` or `List&lt;i64, size: 8&gt;`, written with
    /// <paramref name="arguments"/> at <paramref name="at"/>: the type among what <paramref name="settled"/> may be,
    /// where the resolver left it open beside the variants and traits of its name. One a place
    /// <paramref name="stored"/> must carry every capacity.
    /// </summary>
    public CkType Case(Symbol settled, IReadOnlyList<HirTypeArgument>? arguments, HirSpan at, bool stored)
    {
        var symbol = Refuse.Resolved(settled);
        var type = symbol;
        if (symbol is OpenCaseSymbol open)
        {
            type = open.Candidates.FirstOrDefault(candidate => candidate is not VariantSymbol and not TraitSymbol);
        }

        if (type is null)
        {
            throw Unknown(at);
        }

        var resolved = Named(type, arguments, at);
        if (stored)
        {
            return Stored(resolved, at);
        }

        return resolved;
    }

    /// <summary>
    /// The type of a parameter, of a function or of a lambda: one a `let` may store, or `Fn(Int) -&gt; Bool`, whose
    /// parameters are parameters in turn and whose result a `let` may store. It reads each field of a trait it names.
    /// </summary>
    public CkType ResolveParameter(HirType type)
    {
        if (type is HirFnType function)
        {
            return new FnType([.. function.Parameters.Select(ResolveParameter)], ResolveStored(function.Result));
        }

        return Reading().ResolveStored(type);
    }

    /// <summary>
    /// The record or the data type whose fields are being made now that <paramref name="written"/> names, or null. A
    /// constant of that type, read by a size of those fields, reads itself.
    /// </summary>
    public string? Making(HirType written)
    {
        foreach (var named in written.Nodes.OfType<HirNamedType>())
        {
            if (ValueType(named.Symbol.Value) is { } declared && _making.ContainsKey(declared.Head.Name.Text))
            {
                return declared.Head.Name.Text;
            }
        }

        return null;
    }

    /// <summary>The record or the data type <paramref name="symbol"/> declares, or null.</summary>
    private static HirValueType? ValueType(Symbol symbol)
    {
        if (symbol is RecordSymbol record)
        {
            return record.Record;
        }

        if (symbol is DataSymbol data)
        {
            return data.Data;
        }

        return null;
    }

    /// <summary>
    /// Checks <paramref name="declared"/>, a record or a data type, where it is declared, whether or not a type names
    /// it: each value parameter its head declares, as `n: Size`, is of a type that holds numbers. One that declares no
    /// parameter is its one type, made here; a generic one is made once per instance, the first time it is named.
    /// </summary>
    public void Declare(HirValueType declared)
    {
        foreach (var parameter in declared.Head.Generics?.Parameters ?? [])
        {
            ValueOf(declared.Head.Name.Text, parameter);
        }

        if (declared.Head.Generics is null)
        {
            Instance(declared, []);
        }
    }

    /// <summary>
    /// <paramref name="declared"/> at <paramref name="arguments"/>, one per type parameter, as `Point`,
    /// `Pair&lt;Int, Bool&gt;`, `Option&lt;Int&gt;` or `Option&lt;T&gt;`: a record whose fields, or a data type whose
    /// variants, are made once, the first time it is named, so it is recorded before they are. A type met again while
    /// its fields are made holds itself, which <see cref="FiniteTypes"/> refuses. The one made is spelled by what its
    /// arguments are, whichever alias the first name of it wrote: `Option&lt;Int&gt;` and `Option&lt;i64&gt;` are one
    /// type, `Option&lt;i64&gt;`, whose variants hold an `i64`. The type answered is the one written, so a slot keeps its
    /// alias.
    /// </summary>
    public CkType Instance(HirValueType declared, IReadOnlyList<CkType> arguments, HirSpan? at = null)
    {
        var type = declared.Instance(arguments);
        if (!_instanced.TryAdd(type, null))
        {
            return type;
        }

        var name = declared.Head.Name.Text;
        var spelled = arguments.Select(Substitution.Spelled).ToList();
        var bound = (declared.Head.Generics?.Parameters ?? []).Zip(spelled).ToDictionary(pair => (HirNode)pair.First, pair => pair.Second);
        var instantiation = _instantiation;
        if (at is { } written)
        {
            instantiation = Making(written, () => $"`{type}`");
        }

        var resolver = Binding(bound, instantiation);
        _making[name] = type;
        ICheckedValueType made;
        try
        {
            made = _instanced[type] = RecordDeclarations.Resolve(declared, declared.Instance(spelled), resolver, _sink);
        }
        finally
        {
            _making.Remove(name);
        }

        if (!arguments.Any(Substitution.Holds))
        {
            _instances.Add(made);
        }

        return type;
    }

    /// <summary>
    /// The record or data type <paramref name="type"/> names, made by <see cref="Instance"/>: when no type named it
    /// before, the instance of the generic one <paramref name="generic"/> answers by its name, as a specialisation names
    /// `Option&lt;i64&gt;` for `Option&lt;T&gt;` or `Pair&lt;i64, u8&gt;` for `Pair&lt;A, B&gt;`. Null when it is no such
    /// type, or one refused.
    /// </summary>
    public ICheckedValueType? Instanced(CkType type, Func<string, HirValueType?> generic)
    {
        if (_instanced.TryGetValue(type, out var made))
        {
            return made;
        }

        if (type is IDeclaredType { Arguments.Count: > 0 } instance && generic(instance.Declared) is { } declared)
        {
            return _instanced.GetValueOrDefault(Instance(declared, instance.Arguments));
        }

        return null;
    }

    /// <summary>
    /// This resolver for the signature and body of <paramref name="fn"/>, in which each type parameter it takes names
    /// itself: its impl's, which the impl's head wrote, then those it makes, its trait's and its own, each with what its
    /// guard gives: the floor types it lists, or the traits it names. They are written into it once, so its signature and
    /// its body name the same ones. A function without generics reads its types with this resolver.
    /// </summary>
    public TypeResolver Within(HirFn fn)
    {
        var generics = TypeParameters(fn);
        if (generics.Where((parameter, index) => generics.Take(index).Any(earlier => earlier.Name.Text == parameter.Name.Text)).Any())
        {
            // The resolver refused a type parameter declared twice, whose own symbol no name reaches.
            throw new ReportedRefusal();
        }

        if (!fn.Generics.Holds(_phase))
        {
            IReadOnlyList<TypeParameter> taken = fn.Declares.Value is ImplMethodSymbol { Impl: var impl }
                ? impl.TypeParameters.Written(_phase) ?? throw new ReportedRefusal()
                : [];
            var made = generics.Skip(taken.Count).ToList();
            var guards = Guards(fn);
            fn.Generics.Write(_phase, [.. taken, .. made.Select((parameter, index) => new TypeParameter(fn, taken.Count + index, generics.Count,
                parameter.Name.Text, Guard(parameter, guards)) { Value = ValueOf(fn.Name.Text, parameter) })]);
        }

        var written = fn.Generics.Written(_phase) ?? throw new ReportedRefusal();
        if (written.Count == 0)
        {
            return this;
        }

        var bound = generics.Zip(written).ToDictionary(pair => (HirNode)pair.First, pair => (CkType)pair.Second);
        foreach (var (parameter, type) in generics.Zip(written))
        {
            if (parameter.Trait is { } stands)
            {
                bound[stands] = type;
            }
        }

        return Binding(bound);
    }

    /// <summary>
    /// What guards <paramref name="parameter"/>, one a function makes: the trait a parameter's type names, when it stands
    /// for that type, a trait of one type parameter; else what its `where` gives it, as <paramref name="guards"/> holds.
    /// </summary>
    private TypeGuard Guard(HirTypeParameter parameter, Dictionary<HirTypeParameter, TypeGuard> guards)
    {
        if (parameter.Trait is not { } stands)
        {
            return guards.GetValueOrDefault(parameter, TypeGuard.None);
        }

        var trait = ((TraitSymbol)Refuse.Resolved(stands.Symbol.Value)).Trait;
        var arity = trait.Head.Generics?.Parameters.Count ?? 0;
        if (arity != 1)
        {
            throw Refuse.At(_sink, stands.Span, stands.Name,
                $"`{trait.Head.Name.Text}` takes {Plural.Of(arity, "type parameter")}, and a parameter's type names a trait of one alone so far: not delivered yet",
                "Name a trait of one type parameter, as `Area` of `trait Area<T>`.", ErrorCodes.TraitAsType);
        }

        return new GivingGuard([trait]);
    }

    /// <summary>
    /// This resolver for the head of <paramref name="impl"/>, `Describe&lt;Option&lt;T&gt;&gt;`, which binds `T`, in
    /// which each type parameter it takes names itself, owned by it and guarded as its `where` says. They are written
    /// into it once, so its head and its methods name the same ones.
    /// </summary>
    public TypeResolver Within(HirImpl impl)
    {
        var generics = impl.Bound.Value;
        if (!impl.TypeParameters.Holds(_phase))
        {
            var guards = Guards(impl.Where?.Guards ?? []);
            impl.TypeParameters.Write(_phase, [.. generics.Select((parameter, index) =>
                new TypeParameter(impl, index, generics.Count, parameter.Name.Text, guards.GetValueOrDefault(parameter, TypeGuard.None)) { Value = ValueOf(impl.Written, parameter) })]);
        }

        var written = impl.TypeParameters.Written(_phase) ?? throw new ReportedRefusal();
        return written.Count == 0 ? this : Binding(generics.Zip(written).ToDictionary(pair => (HirNode)pair.First, pair => (CkType)pair.Second));
    }

    /// <summary>What <paramref name="parameter"/> stands for here: a type parameter within its function, or what an instance pins it to.</summary>
    public CkType? Parameter(TypeParameterSymbol parameter) => _bound.GetValueOrDefault(parameter.Declaration);

    /// <summary>
    /// The type parameters <paramref name="fn"/> takes, in the order of its <see cref="HirFn.Generics"/>: first its
    /// impl's, as `T` of `impl Describe&lt;Option&lt;T&gt;&gt;`, or its trait's, as `T` of `trait Double&lt;T&gt;`,
    /// whose value parameters, as `size: Size`, name no type, then its own, as `n` of `fn made&lt;n: Size&gt;()`, and
    /// last those its guards and its parameters' types bind, as `T` and `n` of `fn first(xs: List&lt;T, size: n&gt;)`.
    /// </summary>
    public static IReadOnlyList<HirTypeParameter> TypeParameters(HirFn fn) => [.. Taken(fn), .. fn.Signature.Generics?.Parameters ?? [], .. fn.Bound.Value];

    /// <summary>The type parameters <paramref name="fn"/> takes from its impl or its trait.</summary>
    public static IReadOnlyList<HirTypeParameter> Taken(HirFn fn)
    {
        if (fn.Declares.Value is ImplMethodSymbol { Impl: var impl })
        {
            return impl.Bound.Value;
        }

        if (fn.Declares.Value is TraitMethodSymbol { Trait.Head.Generics.Parameters: var declared })
        {
            return [.. declared.Where(parameter => parameter.Type is null)];
        }

        return [];
    }

    /// <summary>
    /// The number <paramref name="written"/>, one side of a bound, stands for here: a size, a value parameter this
    /// resolver binds, or an operation on two of those by `+`, `*` or `-`, which a bound computes over the integers, so a
    /// difference may fall below zero. A size past what a bound computes with, or a value parameter that has no number
    /// here, is refused.
    /// </summary>
    public Polynomial Number(HirTypeArgument written) => Computed(written, BoundSize, BoundName, natural: false);

    /// <summary>The number <paramref name="size"/>, a size a bound writes; one past the integers a bound computes with is refused.</summary>
    private Polynomial BoundSize(HirSize size)
    {
        if (!IntegerLiterals.TryRead(size.Literal, out var value))
        {
            throw Refuse.At(_sink, size.Span, $"`{size.Literal.Text}` is past the greatest number a bound compares, {Int128.MaxValue}",
                "Bound value parameters by numbers a type can take.", ErrorCodes.BoundForm);
        }

        return Polynomial.Number(value);
    }

    /// <summary>The number the value parameter <paramref name="named"/> names in a bound stands for here; one with none here is refused.</summary>
    private Polynomial BoundName(HirType named)
    {
        var parameter = (TypeParameterSymbol)Refuse.Resolved(((HirNamedType)named).Symbol.Value);
        if (_bound.GetValueOrDefault(parameter.Declaration) is { } bound && ComputedSize.Read(bound) is { } number)
        {
            return number;
        }

        throw Refuse.At(_sink, named.Span, $"`{parameter.Name.Text}` has no number here, and a bound compares numbers alone",
            "Bound value parameters of the function or of its impl.", ErrorCodes.BoundForm);
    }

    /// <summary>This resolver inside type arms, where each type parameter <paramref name="narrowing"/> narrows names its member.</summary>
    public TypeResolver Narrowed(Substitution narrowing) =>
        Binding(_bound.ToDictionary(pair => pair.Key, pair => pair.Value.Accept(narrowing)));

    /// <summary>
    /// The type parameter <paramref name="guard"/>, the guard of a match arm's `where`, tests, and the narrower guard that decides
    /// it, read as a function's guard is: the type parameter is one this resolver binds, guarded or not.
    /// </summary>
    public (TypeParameter Parameter, TypeGuard Narrower) Test(HirGuard guard)
    {
        if (Refuse.Resolved(guard.Symbol.Value) is TypeParameterSymbol symbol && _bound.GetValueOrDefault(symbol.Declaration) is TypeParameter parameter)
        {
            return (parameter, Gives(guard));
        }

        throw Refuse.At(_sink, guard.Span, guard.Name, $"`{guard.Name.Text}` is no type parameter here, so an arm cannot test it",
            "Test a type parameter of the function or of its impl, as in `| Some(t) where T is Area =>`.", ErrorCodes.UnknownType);
    }

    /// <summary>
    /// What each guard of <paramref name="fn"/>'s `where` gives, and of its trait's when it is a trait's method, by the
    /// type parameter it guards, which the resolver bound it to.
    /// </summary>
    private Dictionary<HirTypeParameter, TypeGuard> Guards(HirFn fn)
    {
        IEnumerable<HirGuard> guards = fn.Signature.Where?.Guards ?? [];
        if (fn.Declares.Value is TraitMethodSymbol { Trait.Where: { } where })
        {
            guards = guards.Concat(where.Guards);
        }

        return Guards(guards);
    }

    /// <summary>What each of <paramref name="written"/> gives, by the type parameter it guards.</summary>
    private Dictionary<HirTypeParameter, TypeGuard> Guards(IEnumerable<HirGuard> written)
    {
        var guards = new Dictionary<HirTypeParameter, TypeGuard>();
        foreach (var guard in written)
        {
            // The resolver bound each guard to a type parameter its function declares, or refused it.
            var guarded = (HirTypeParameter)((TypeParameterSymbol)Refuse.Resolved(guard.Symbol.Value)).Declaration;
            if (!guards.TryAdd(guarded, Gives(guard)))
            {
                // The resolver refused a type parameter guarded twice.
                throw new ReportedRefusal();
            }
        }

        return guards;
    }

    /// <summary>
    /// What <paramref name="guard"/> gives: the floor types it joins with `or`, or the traits it joins with `and` or with
    /// `or`, one word throughout, each once. Its first entry decides floor types or traits, and a guard of both is a
    /// later slice. A guard never names a data type, a record, a newtype or a list.
    /// </summary>
    public TypeGuard Gives(HirGuard guard)
    {
        List<(Token? Joiner, HirType Type)> types = [(null, guard.First), .. guard.Joined.Select(joined => ((Token?)joined.Joiner, joined.Type))];
        foreach (var (_, written) in types)
        {
            RequireNoValueType(guard, written);
        }

        var trait = TraitOf(types[0].Type) is not null;
        string word;
        if (!trait)
        {
            word = Syntax.Or;
        }
        else if (types.Count > 1)
        {
            word = types[1].Joiner!.Text;
        }
        else
        {
            word = Syntax.And;
        }

        var members = new List<CkType>();
        var traits = new List<HirTrait>();
        foreach (var (joiner, written) in types)
        {
            var named = TraitOf(written);
            RequireKind(guard, written, named, trait);
            if (joiner is not null && joiner.Text != word)
            {
                if (trait)
                {
                    throw Refuse.At(_sink, guard.Span, joiner, $"this guard joins its traits with `{word}`, and `and` and `or` in one guard are not delivered yet",
                        $"Join every trait of the guard with one word, as in `where T is Area {word} Sides`.", ErrorCodes.NotDelivered);
                }

                throw Refuse.At(_sink, guard.Span, joiner, $"`and` joins traits in a guard, and `{Spans.Text(written.Span)}` is no trait: a type is never two floor types at once",
                    "Join the floor types a type parameter may take with `or`, as in `where T is i32 or i64`.", ErrorCodes.GuardAndOfFloorTypes);
            }

            if (trait)
            {
                traits.Add(Trait(guard, (HirNamedType)written, named!, traits));
            }
            else
            {
                members.Add(Member(guard, written, members));
            }
        }

        if (!trait)
        {
            return new UnionGuard(members);
        }

        if (word == Syntax.Or)
        {
            return new EitherGuard(traits);
        }

        return new GivingGuard(traits);
    }

    /// <summary>The trait <paramref name="written"/> names, or null when it names none.</summary>
    private static HirTrait? TraitOf(HirType written) =>
        written is HirNamedType named && Refuse.Resolved(named.Symbol.Value) is TraitSymbol trait ? trait.Trait : null;

    /// <summary>
    /// Refuses <paramref name="written"/>, an entry of <paramref name="guard"/>, when it names a type that is no trait
    /// and no floor type: a data type, a record, a newtype or a list, bare or at its arguments, or an alias of one. A
    /// guard asks for any type that holds a trait; a function over a data type or a list writes the type out, so its
    /// structure and a list's capacity stay in the signature, and the help shows that form.
    /// </summary>
    private void RequireNoValueType(HirGuard guard, HirType written)
    {
        if (TraitOf(written) is not null)
        {
            return;
        }

        var head = ValueHead(written);
        if (head is null)
        {
            var resolved = Resolve(written);
            if (resolved is not (ListType or DataType or RecordType or DistinctType))
            {
                return;
            }

            // An alias of a list, as the bare `String`, shows the form of any list.
            head = resolved is ListType ? _stdlib.Newtype(ListType.ListName)?.Head : null;
        }

        var parameters = head?.Generics?.Parameters ?? [];
        string form;
        if (head is null)
        {
            form = $"fn f(x: {Spans.Text(written.Span)})";
        }
        else if (parameters.Count == 0)
        {
            form = $"fn f(x: {head.Name.Text})";
        }
        else
        {
            var applied = DataType.Applied(head.Name.Text, parameters, [.. parameters.Select(parameter => parameter.Name.Text)]);
            form = $"fn f(x: {applied})";
        }

        throw Refuse.At(_sink, written.Span,
            $"the guard of `{guard.Name.Text}` names `{Spans.Text(written.Span)}`, which is no trait, and a guard names traits, never a data type, a record, a newtype or a list",
            $"Write the type out in the parameter, as in `{form}`; a guard asks for a trait, as in `where {guard.Name.Text} is Area`.",
            ErrorCodes.GuardNamesValueType);
    }

    /// <summary>The head of the record, data type, newtype, distinct type or generic alias <paramref name="written"/> names, or null.</summary>
    private static HirTypeHead<HirTypeParameter>? ValueHead(HirType written)
    {
        if (written is not HirNamedType named)
        {
            return null;
        }

        return Refuse.Resolved(named.Symbol.Value) switch
        {
            RecordSymbol record => record.Record.Head,
            DataSymbol data => data.Data.Head,
            NewtypeSymbol newtype => newtype.Newtype.Head,
            DistinctSymbol distinct => distinct.Distinct.Head,
            AliasSymbol { Alias: { Head.Generics: not null } alias } => alias.Head,
            _ => null,
        };
    }

    /// <summary>The floor type <paramref name="written"/> in <paramref name="guard"/>, a Floor leaf the guard lists once.</summary>
    private CkType Member(HirGuard guard, HirType written, List<CkType> members)
    {
        var member = Resolve(written);
        if (!_stdlib.IsLeaf(member))
        {
            throw Refuse.At(_sink, written.Span, $"`{member}` is no floor type, and a guard lists floor types so far",
                "Guard with floor types joined by `or`, as in `where T is i32 or i64`; other guards are the next vertical.",
                ErrorCodes.GuardMemberNotFloor);
        }

        if (members.Contains(member))
        {
            throw Refuse.At(_sink, written.Span, $"the guard of `{guard.Name.Text}` lists `{member}` twice", "List each type once; an alias is the type it names.", ErrorCodes.GuardMemberTwice);
        }

        return member;
    }

    /// <summary>
    /// The trait <paramref name="written"/> names in <paramref name="guard"/>, once, of one type parameter: `T is Area`
    /// asks for the one application `Area&lt;T&gt;`. A trait of several is guarded by its application, as in
    /// `T is Add&lt;T, T, T&gt;`, which is not delivered yet.
    /// </summary>
    private HirTrait Trait(HirGuard guard, HirNamedType written, HirTrait trait, List<HirTrait> traits)
    {
        var arity = trait.Head.Generics?.Parameters.Count ?? 0;
        if (written.Arguments is not null)
        {
            var arguments = new HirSpan(written.Span.File, new TextSpan(written.Name.Span.End, written.Span.Span.End - written.Name.Span.End), false);
            throw Refuse.At(_sink, arguments,
                $"a guard of the application `{Spans.Text(written.Span)}` is not delivered yet: a guard names a trait of one type parameter bare so far",
                $"Guard with a trait of one type parameter, as in `where {guard.Name.Text} is {(arity == 1 ? trait.Head.Name.Text : "Area")}`.", ErrorCodes.NotDelivered);
        }

        if (arity != 1)
        {
            throw Refuse.At(_sink, written.Span,
                $"`{trait.Head.Name.Text}` takes {Plural.Of(arity, "type parameter")}, and a guard names a trait of one alone so far: not delivered yet",
                "Guard with a trait of one type parameter, as `Area` in `trait Area<T>`.", ErrorCodes.NotDelivered);
        }

        if (traits.Contains(trait))
        {
            throw Refuse.At(_sink, written.Span, $"the guard of `{guard.Name.Text}` names `{trait.Head.Name.Text}` twice", "Name each trait once.", ErrorCodes.GuardMemberTwice);
        }

        return trait;
    }

    /// <summary>
    /// <paramref name="written"/> names a trait, <paramref name="named"/>, when <paramref name="trait"/> is true, else a
    /// type: a guard of both is a later slice.
    /// </summary>
    private void RequireKind(HirGuard guard, HirType written, HirTrait? named, bool trait)
    {
        if ((named is not null) != trait)
        {
            throw Refuse.At(_sink, written.Span,
                $"the guard of `{guard.Name.Text}` mixes floor types and traits, and `{Spans.Text(written.Span)}` is {(named is not null ? "a trait" : "no trait")}: not delivered yet",
                "Guard with floor types joined by `or`, as in `where T is i32 or i64`, or with traits joined by `and`, as in `where T is Area and Sides`.", ErrorCodes.NotDelivered);
        }
    }

    /// <summary>
    /// The type of the value <paramref name="parameter"/>, which a function, an impl or a newtype named
    /// <paramref name="owner"/> declares, stands for when it is marked a value parameter by its type, as `p: Size`, or by
    /// the part it binds: a type each of whose values is known when compiling, an integer type or an enumeration, as
    /// <see cref="Enumeration"/> says; null for a bare one, a type parameter.
    /// </summary>
    private CkType? ValueOf(string owner, HirTypeParameter parameter)
    {
        if (parameter.Binds?.Symbol.Value is TraitFieldSymbol field)
        {
            return ValueOf(field.Trait.Head.Name.Text, field.Field);
        }

        if (parameter.Kind is not { } written)
        {
            return null;
        }

        var kind = Resolve(written);
        if (kind is IntegerType or ListType { HoldsText: true, Known: not null } || Enumeration(kind) is not null)
        {
            return kind;
        }

        throw Refuse.At(_sink, written.Span,
            $"`{owner}` declares `{parameter.Name.Text}` of `{Spans.Text(written.Span)}`, whose values are not known when compiling",
            $"Declare `{parameter.Name.Text}` of an integer type, as `{parameter.Name.Text}: Size`, of a string, as `{parameter.Name.Text}: String`, or of a data type whose variants carry nothing, as `data Currency {{ | USD | EUR }}`.",
            ErrorCodes.SizeOutsideItsType);
    }

    /// <summary>
    /// The data type <paramref name="kind"/> is, by any name, when it is an enumeration, of no type parameters and whose
    /// every variant carries nothing, as `data Currency { | USD | EUR }`, so each of its values is known when compiling;
    /// else null.
    /// </summary>
    private CheckedData? Enumeration(CkType kind)
    {
        if (kind is not DataType { Arguments.Count: 0 } data)
        {
            return null;
        }

        if (_instanced.GetValueOrDefault(data) is not CheckedData declared)
        {
            return null;
        }

        if (declared.Variants.Any(variant => variant.Fields.Count > 0))
        {
            return null;
        }

        return declared;
    }

    /// <summary>This resolver with <paramref name="bound"/> naming the type each type parameter declaration in it takes.</summary>
    private TypeResolver Binding(IReadOnlyDictionary<HirNode, CkType> bound) => Binding(bound, _instantiation);

    /// <summary>This resolver with <paramref name="bound"/>, inside <paramref name="instantiation"/>, the instance that binds them.</summary>
    private TypeResolver Binding(IReadOnlyDictionary<HirNode, CkType> bound, Instantiation? instantiation) =>
        new(_stdlib, _phase, _constants, _roster, _sink, bound, _expanding, _instances, _instanced, _making, instantiation, _reading);

    /// <summary>This resolver where a parameter's type stands, which reads each field of a trait it names.</summary>
    private TypeResolver Reading() =>
        new(_stdlib, _phase, _constants, _roster, _sink, _bound, _expanding, _instances, _instanced, _making, _instantiation, reading: true);

    /// <summary>An instance of a generic function or type, which the program makes at <paramref name="At"/> and a refusal names <paramref name="Name"/>.</summary>
    private sealed record Instantiation(HirSpan At, Func<string> Name);

    /// <summary>
    /// The instance a type of value parameters written at <paramref name="at"/> and named <paramref name="name"/> is
    /// made in: the one this resolver is inside, which answers for it, or else that type itself, a record's, a data
    /// type's, an alias's or a newtype's alike.
    /// </summary>
    private Instantiation Making(HirSpan at, Func<string> name) => _instantiation ?? new(at, name);

    /// <summary>
    /// The type arguments of a generic record or data type: a stored type per type parameter, and per value parameter the
    /// number it takes, as `n` of `record Buffer&lt;n: Size&gt;`.
    /// </summary>
    private List<CkType> Arguments(HirSpan type, HirValueType generic, IReadOnlyList<HirTypeArgument> arguments)
    {
        var owner = generic.Head.Name.Text;
        var parameters = generic.Head.Generics!.Parameters;
        var applied = Applied(owner, parameters, arguments, type);
        var resolved = new List<CkType>();
        foreach (var (parameter, argument) in parameters.Zip(applied))
        {
            var each = Argument(owner, parameter, argument);
            if (parameter.Type is null)
            {
                each = Stored(each, argument.Span);
            }

            resolved.Add(each);
        }

        return resolved;
    }

    /// <summary>
    /// <paramref name="written"/>, written for <paramref name="owner"/>, a generic record, a generic data type, an alias, a
    /// newtype, a trait or a function, at <paramref name="at"/>: one per parameter of <paramref name="parameters"/>, each
    /// in its place, as <see cref="Placed"/> puts it, and of its kind.
    /// </summary>
    public IReadOnlyList<HirTypeArgument> Applied(string owner, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<HirTypeArgument> written, HirSpan at)
    {
        var arguments = Placed(owner, parameters, written);
        if (arguments.Count != parameters.Count)
        {
            throw Refuse.At(_sink, at,
                $"`{owner}` takes {Plural.Of(parameters.Count, TypeArgumentWord)}, found {arguments.Count}",
                $"Write one type argument per parameter, as in `{DataType.Applied(owner, parameters, [.. parameters.Select(parameter => parameter.Name.Text)])}`.",
                ErrorCodes.TypeArity);
        }

        return [.. parameters.Zip(arguments).Select(pair => OfKind(owner, pair.First, pair.Second))];
    }

    /// <summary>
    /// What each of <paramref name="written"/>, written for <paramref name="owner"/>, gives, in the place of the part it
    /// gives among <paramref name="parameters"/>, as <see cref="Places"/> puts it, and the default of each part left out
    /// that gives one: a part left out with no default before one that is given is refused; one left out after every
    /// given part leaves fewer arguments, which the arity refuses, as it refuses more arguments than parts.
    /// </summary>
    private List<HirTypeArgument> Placed(string owner, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<HirTypeArgument> written)
    {
        var placed = Places(owner, parameters, written);
        if (placed.Count > parameters.Count)
        {
            return [.. placed.Values];
        }

        var arguments = new List<HirTypeArgument>();
        for (var at = 0; at < parameters.Count; at++)
        {
            if (placed.TryGetValue(at, out var given))
            {
                arguments.Add(given);
                continue;
            }

            if (parameters[at].Default is { } fallback)
            {
                arguments.Add(fallback);
                continue;
            }

            var after = NextGiven(placed, at);
            if (after is null)
            {
                break;
            }

            var missing = parameters[at].Name.Text;
            var next = placed[after.Value];
            throw Refuse.At(_sink, next.Span, $"`{owner}` is given its part `{parameters[after.Value].Name.Text}`, and no argument gives `{missing}` before it",
                $"Give `{missing}` too, by its position or as `{missing}: …`.", ErrorCodes.TypeArity);
        }

        return arguments;
    }

    /// <summary>
    /// The place of the part given next after <paramref name="at"/> in the parameters' order, whatever order the
    /// arguments are written in, since <paramref name="placed"/> holds them by place; null when none after it is given.
    /// </summary>
    private static int? NextGiven(SortedDictionary<int, HirTypeArgument> placed, int at)
    {
        foreach (var place in placed.Keys)
        {
            if (place > at)
            {
                return place;
            }
        }

        return null;
    }

    /// <summary>
    /// What each of <paramref name="written"/>, written for <paramref name="owner"/>, gives, by the place of the part it
    /// gives among <paramref name="parameters"/>: one given by its position gives the part at it, and one named by its
    /// part the part of that name, so the two are one form from here on. A part given twice is refused.
    /// </summary>
    private SortedDictionary<int, HirTypeArgument> Places(string owner, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<HirTypeArgument> written)
    {
        var placed = new SortedDictionary<int, HirTypeArgument>();
        for (var index = 0; index < written.Count; index++)
        {
            var argument = written[index];
            var at = index;
            if (argument is HirPart part)
            {
                at = Place(owner, parameters, part);
            }

            if (!placed.TryAdd(at, argument.Given))
            {
                var name = parameters[at].Name.Text;
                throw Refuse.At(_sink, argument.Span, $"`{owner}` is given its part `{name}` twice",
                    $"Give each part once, by its position or by its name, `{name}: …`.", ErrorCodes.PartTwice);
            }
        }

        return placed;
    }

    /// <summary>
    /// The place among <paramref name="parameters"/>, which <paramref name="owner"/> declares, of the one
    /// <paramref name="part"/>, which the resolver settled, names: the one of its name. The method that answers a call on
    /// a value settles which parameters its parts name, so a part it does not declare is refused here. A part the
    /// resolver refused stops it, reported once already.
    /// </summary>
    private int Place(string owner, IReadOnlyList<HirTypeParameter> parameters, HirPart part)
    {
        if (part.Symbol.Value is UnresolvedSymbol)
        {
            throw new ReportedRefusal();
        }

        for (var index = 0; index < parameters.Count; index++)
        {
            if (parameters[index].Name.Text == part.Name.Text)
            {
                return index;
            }
        }

        var parts = string.Join(", ", parameters.Select(parameter => $"`{parameter.Name.Text}`"));
        var help = parts.Length == 0 ? $"`{owner}` declares no part; write it without one." : $"Name one of the parts `{owner}` declares: {parts}.";
        throw Refuse.At(_sink, part.Span, part.Name, $"`{owner}` declares no part `{part.Written}`", help, ErrorCodes.UnknownPart);
    }

    /// <summary>
    /// What each of <paramref name="written"/>, the type arguments a call writes after the name of <paramref name="owner"/>
    /// at <paramref name="at"/>, gives, by the place of the part it gives among <paramref name="parameters"/>, the
    /// function's own type parameters, as <see cref="Places"/> puts it: a type for a type parameter, and for a value
    /// parameter a number, a value parameter of the caller, a variant, or a size computed from those. A part the call
    /// leaves out is the call's values' to pin.
    /// </summary>
    public IReadOnlyDictionary<int, (CkType Type, HirTypeArgument Written)> CallArguments(string owner, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<HirTypeArgument> written, HirSpan at)
    {
        if (written.Count > parameters.Count)
        {
            throw Refuse.At(_sink, at,
                $"`{owner}` takes {Plural.Of(parameters.Count, TypeArgumentWord)} after its name, found {written.Count}",
                $"Write at most one type argument per type parameter `{owner}` declares, by its position or by its name; its values pin the rest.",
                ErrorCodes.TypeArity);
        }

        var named = new Dictionary<int, (CkType Type, HirTypeArgument Written)>();
        foreach (var (place, argument) in Places(owner, parameters, written))
        {
            var parameter = parameters[place];
            named[place] = (Argument(owner, parameter, OfKind(owner, parameter, argument)), argument);
        }

        return named;
    }

    /// <summary>
    /// <paramref name="argument"/>, which <paramref name="owner"/> takes for <paramref name="parameter"/>, of its kind: a
    /// type for a type parameter, and for a value parameter, as `size: Size`, a number its type holds: a size or a name of
    /// one, or an operation on them by `+`, `-` or `*`.
    /// </summary>
    private HirTypeArgument OfKind(string owner, HirTypeParameter parameter, HirTypeArgument argument)
    {
        if (parameter.Type is null)
        {
            if (argument is not HirType)
            {
                throw Refuse.At(_sink, argument.Span, $"`{owner}` takes a type here, not a size",
                    $"Write a type, as in `{owner}<Int>`.", ErrorCodes.TypeArgumentKind);
            }

            return argument;
        }

        if (argument is HirText text)
        {
            Text(owner, parameter, text);
            return argument;
        }

        foreach (var number in Numbers(argument))
        {
            if (number is HirSize size)
            {
                Value(owner, parameter, size);
            }
            else
            {
                RequireNumber(owner, parameter, (HirType)number);
            }
        }

        return argument;
    }

    /// <summary>The sizes and the names <paramref name="argument"/> computes from, in the order it writes them; itself when it is one.</summary>
    private static IEnumerable<HirTypeArgument> Numbers(HirTypeArgument argument)
    {
        if (argument is HirSizeOperation operation)
        {
            return [.. Numbers(operation.Left), .. Numbers(operation.Right)];
        }

        return [argument];
    }

    /// <summary>
    /// Refuses <paramref name="written"/>, a name <paramref name="owner"/> takes for its value parameter
    /// <paramref name="parameter"/>, unless it stands for a value of the parameter's type: a value parameter, a number
    /// the type holds, which an instance or an alias pins it to or a constant holds, or a variant of the enumeration it
    /// is.
    /// </summary>
    private void RequireNumber(string owner, HirTypeParameter parameter, HirType written)
    {
        var bound = Bound(written, parameter);
        if (bound is TypeParameter { Value: null })
        {
            throw Refuse.At(_sink, written.Span, $"`{owner}` takes a size here, and `{Spans.Text(written.Span)}` is a type parameter, which stands for a type",
                $"Write a size, as in `8`, or a value parameter a part binds, as `p` of `impl Area<{owner}<{parameter.Name.Text}: p>>`.",
                ErrorCodes.TypeArgumentKind);
        }

        if (bound is null && written is HirNamedType { Symbol.Value: OpenVariantSymbol or VariantSymbol })
        {
            Held(owner, parameter, null, written.Span, $"`{Spans.Text(written.Span)}`");
        }

        if (bound is not (TypeParameter or ValueArgument or ComputedSize))
        {
            throw Refuse.At(_sink, written.Span, $"`{owner}` takes a size here, not a type", "Write a size, as in `8`.", ErrorCodes.TypeArgumentKind);
        }

        if (bound is ValueArgument { Number: { } value })
        {
            Held(owner, parameter, value, written.Span, $"`{Spans.Text(written.Span)}`, {value},");
        }
    }

    /// <summary>
    /// What <paramref name="written"/>, a bare name of a type parameter, a size that names a constant or a variant, stands
    /// for here as <paramref name="parameter"/>: the type parameter or the value parameter this resolver binds it to, the
    /// number an instance pins it to, the number the constant holds, or the variant of the enumeration the parameter is
    /// of; null for any other type, and for a variant of another type.
    /// </summary>
    private CkType? Bound(HirType written, HirTypeParameter parameter)
    {
        if (written is not HirNamedType { Arguments: null } named)
        {
            return null;
        }

        if (Checker.Named.Constant(named) is { } constant)
        {
            return new ValueArgument(_constants.Size(constant, named.Span));
        }

        var symbol = Refuse.Resolved(named.Symbol.Value);
        if (symbol is OpenVariantSymbol open)
        {
            return Variant(open.Candidates, parameter);
        }

        if (symbol is VariantSymbol settled)
        {
            return Variant([settled], parameter);
        }

        if (symbol is TypeParameterSymbol declared)
        {
            return _bound.GetValueOrDefault(declared.Declaration);
        }

        return null;
    }

    /// <summary>
    /// The variant among <paramref name="candidates"/> that the enumeration <paramref name="parameter"/> is of declares,
    /// as the value a type takes for it, as `USD` or `Currency::USD` of `currency: Currency`; null when the parameter is
    /// of no enumeration or its enumeration declares none of them.
    /// </summary>
    private ValueArgument? Variant(IReadOnlyList<VariantSymbol> candidates, HirTypeParameter parameter)
    {
        if (Enumeration(Resolve(parameter.Type!)) is not { } enumeration)
        {
            return null;
        }

        foreach (var variant in enumeration.Variants)
        {
            if (candidates.Any(candidate => candidate.Variant == variant.Declaration))
            {
                return new ValueArgument(variant.Type);
            }
        }

        return null;
    }

    /// <summary>
    /// The number <paramref name="size"/> writes for <paramref name="parameter"/>, a value parameter of
    /// <paramref name="owner"/> such as `size: Size`, which the type the parameter declares must hold: an integer type
    /// that holds it. A type of any other kind holds no number.
    /// </summary>
    private Int128 Value(string owner, HirTypeParameter parameter, HirSize size)
    {
        Int128? written = null;
        if (IntegerLiterals.TryRead(size.Literal, out var value))
        {
            written = value;
        }

        return Held(owner, parameter, written, size.Span, $"`{size.Literal.Text}`");
    }

    /// <summary>
    /// <paramref name="value"/>, a number written or named at <paramref name="at"/> as <paramref name="spelled"/> says,
    /// or null for no number, when the type <paramref name="parameter"/> of <paramref name="owner"/> declares holds it:
    /// an integer type that holds it. A type of any other kind holds no number.
    /// </summary>
    private Int128 Held(string owner, HirTypeParameter parameter, Int128? value, HirSpan at, string spelled)
    {
        var type = Resolve(parameter.Type!);
        if (type is IntegerType integer && value is { } number && integer.Holds(number))
        {
            return number;
        }

        throw Refuse.At(_sink, at, $"`{owner}` takes a `{type}` for `{parameter.Name.Text}`, and {spelled} is no `{type}`", Values(type, parameter),
            ErrorCodes.SizeOutsideItsType);
    }

    /// <summary>
    /// The text <paramref name="text"/> writes for <paramref name="parameter"/>, a value parameter of
    /// <paramref name="owner"/> such as `suffix: String`, which the type the parameter declares must hold: a string of
    /// at least as many bytes. A type of any other kind holds no text.
    /// </summary>
    private string Text(string owner, HirTypeParameter parameter, HirText text)
    {
        var type = Resolve(parameter.Type!);
        var bytes = StringLiterals.Bytes(text.Literal).Length;
        if (type is ListType { HoldsText: true, Known: { } most } && bytes <= most)
        {
            return text.Literal.Decoded!;
        }

        throw Refuse.At(_sink, text.Span, $"`{owner}` takes a `{type}` for `{parameter.Name.Text}`, and `{text.Literal.Text}` is no `{type}`", Values(type, parameter),
            ErrorCodes.SizeOutsideItsType);
    }

    /// <summary>The help that says which values <paramref name="type"/>, the type <paramref name="parameter"/> is of, holds.</summary>
    private string Values(CkType type, HirTypeParameter parameter)
    {
        if (type is IntegerType range)
        {
            return $"A `{range}` is a `{range.Leaf}`, a number from {range.Min} to {range.Max}.";
        }

        if (type is ListType { HoldsText: true, Known: { } most })
        {
            return $"A `{type}` is a text of at most {Plural.Of(most, "byte")}, written in quotes, as `\"%\"`.";
        }

        if (Enumeration(type) is { } enumeration)
        {
            return $"A `{type}` is one of its variants: {string.Join(", ", enumeration.Variants.Select(variant => $"`{variant.Name}`"))}.";
        }

        return $"A `{type}` holds no number; declare `{parameter.Name.Text}` of an integer type, as `{parameter.Name.Text}: Size`.";
    }

    /// <summary>
    /// A type the stdlib must declare by name, an alias or a leaf, such as `Int`, the type an integer literal takes. The
    /// resolver refused a stdlib that does not, and no program is checked over it.
    /// </summary>
    public CkType Required(string name)
    {
        var required = _stdlib.Alias(name) is { } alias ? Expand(alias) : _stdlib.Leaf(name);
        return required ?? throw new InvalidOperationException($"the stdlib's `{name}` is no alias and no leaf, though the resolver admitted it");
    }

    /// <summary>
    /// The value parameters <paramref name="alias"/> declares, each of a type that holds numbers: an alias of a type
    /// parameter is not delivered.
    /// </summary>
    private void Parameters(HirAlias alias, IReadOnlyList<HirTypeParameter> parameters)
    {
        foreach (var parameter in parameters)
        {
            if (parameter.Type is null)
            {
                throw Refuse.At(_sink, parameter.Span, parameter.Name,
                    $"`{alias.Name.Text}` declares the type parameter `{parameter.Name.Text}`, and an alias takes value parameters alone so far",
                    $"Declare a value parameter with its type, as in `type {alias.Name.Text}<{parameter.Name.Text}: Size> = …`.", ErrorCodes.TypeParameterOfAlias);
            }

            ValueOf(alias.Name.Text, parameter);
        }
    }

    /// <summary>
    /// The type <paramref name="alias"/>, which declares the value parameters <paramref name="parameters"/>, names at
    /// <paramref name="arguments"/>, written at <paramref name="at"/>: its target with each parameter its number, under
    /// its name and those numbers, as `String&lt;size: 5&gt;`. Each is a number, a value parameter, as `n` of `fn
    /// name(s: String&lt;size: n&gt;)`, which the parameter binds and each instance pins, or a size expression, as `n +
    /// m` of `String&lt;size: n + m&gt;`, which each instance computes.
    /// </summary>
    private CkType Expand(HirAlias alias, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<HirTypeArgument> arguments, HirSpan at)
    {
        Parameters(alias, parameters);
        var values = Values(alias.Name.Text, parameters, arguments, at);
        var named = DataType.Applied(alias.Name.Text, parameters, values);
        var bound = parameters.Zip(values).ToDictionary(pair => (HirNode)pair.First, pair => pair.Second);
        return Binding(bound, Making(at, () => $"`{named}`")).Expanded(alias, named);
    }

    /// <summary>The type <paramref name="alias"/> names, under its name.</summary>
    private CkType Expand(HirAlias alias) => Expanded(alias, alias.Name.Text);

    /// <summary>The target of <paramref name="alias"/>, resolved here, under <paramref name="name"/>; an alias that names itself is refused.</summary>
    private CkType Expanded(HirAlias alias, string name)
    {
        if (!_expanding.Add(alias))
        {
            throw Refuse.At(_sink, alias.Span, alias.Name, $"the alias `{alias.Name.Text}` names itself", "An alias names another type.",
                ErrorCodes.HoldsItself);
        }

        try
        {
            return Resolve(alias.Target) with { Alias = name };
        }
        finally
        {
            _expanding.Remove(alias);
        }
    }

    /// <summary>
    /// The distinct type <paramref name="distinct"/> declares, checked where it is declared: each parameter it declares
    /// is a value parameter, as `places: Size`, whose type holds numbers, and its representation is a type a place may
    /// store. A type parameter, as `T` of `newtype Box&lt;T&gt; = T`, is not delivered: the representation would hold it.
    /// One that declares value parameters is a type at the numbers it takes, each of which makes another type, and its
    /// representation is checked with each parameter standing for any number of its type.
    /// </summary>
    private CkType Declared(HirDistinct distinct)
    {
        var generics = distinct.Head.Generics?.Parameters ?? [];
        if (generics.FirstOrDefault(parameter => parameter.Type is null) is { } typed)
        {
            throw Refuse.At(_sink, typed.Span, typed.Name,
                $"`{distinct.Name.Text}` declares the type parameter `{typed.Name.Text}`, and a newtype over a representation takes value parameters alone so far",
                $"Declare a value parameter with its type, as in `newtype {distinct.Name.Text}<{typed.Name.Text}: Size> = …`.", ErrorCodes.TypeParameterOfDistinct);
        }

        return Standing(distinct);
    }

    /// <summary>
    /// The representation of <paramref name="distinct"/> where each value parameter stands for itself, resolved the first
    /// time it is asked for and read back after. A representation that is the distinct type itself, directly or through
    /// another, is refused: it has no values. A declaration refused holds none, so each newtype of a cycle, as
    /// `newtype Ahead = Behind` and `newtype Behind = Ahead`, is resolved again where it is named, and refused at itself.
    /// </summary>
    private CkType Standing(HirDistinct distinct)
    {
        if (distinct.Standing.Holds(_phase) && distinct.Standing.Written(_phase) is { } resolved)
        {
            return resolved;
        }

        if (!_expanding.Add(distinct))
        {
            throw Refuse.At(_sink, distinct.Span, distinct.Name, $"the newtype `{distinct.Name.Text}` is its own representation",
                "A newtype stands over another type, as in `newtype Meters = Int`.", ErrorCodes.HoldsItself);
        }

        try
        {
            var standing = Representation(distinct, StandingParameters(distinct));
            Write(distinct, standing);
            return standing;
        }
        finally
        {
            _expanding.Remove(distinct);
        }
    }

    /// <summary>Writes <paramref name="standing"/> as the standing representation of <paramref name="distinct"/>, unless its refused declaration was abandoned.</summary>
    private void Write(HirDistinct distinct, CkType standing)
    {
        if (distinct.Standing.Holds(_phase))
        {
            return;
        }

        distinct.Standing.Write(_phase, standing);
    }

    /// <summary>Each value parameter <paramref name="distinct"/> declares, standing for itself, of its type.</summary>
    private IReadOnlyList<CkType> StandingParameters(HirDistinct distinct)
    {
        var generics = distinct.Head.Generics?.Parameters ?? [];
        var parameters = new List<CkType>();
        foreach (var parameter in generics)
        {
            var number = ValueOf(distinct.Name.Text, parameter);
            parameters.Add(new TypeParameter(distinct, parameters.Count, generics.Count, parameter.Name.Text, TypeGuard.None) { Value = number });
        }

        return parameters;
    }

    /// <summary>
    /// What each of <paramref name="arguments"/>, written at <paramref name="at"/> for <paramref name="owner"/>, stands
    /// for, one per parameter of <paramref name="parameters"/> and of its kind: a type for a type parameter, and a number
    /// for a value parameter.
    /// </summary>
    public IReadOnlyList<CkType> Values(string owner, IReadOnlyList<HirTypeParameter> parameters, IReadOnlyList<HirTypeArgument> arguments, HirSpan at) =>
        [.. Applied(owner, parameters, arguments, at).Zip(parameters, (argument, parameter) => Argument(owner, parameter, argument))];

    /// <summary>
    /// What <paramref name="argument"/>, which <see cref="OfKind"/> held to its kind, stands for as
    /// <paramref name="owner"/>'s <paramref name="parameter"/>: a type for a type parameter; for a value parameter the
    /// number a size writes, the value parameter a name stands for, which must be of the parameter's type, the number
    /// an instance pins it to, or the number the constant a name reads holds, or the size an operation on those
    /// computes, which is refused where no instance holds it: at the instance that makes it, or where it is written.
    /// </summary>
    private CkType Argument(string owner, HirTypeParameter parameter, HirTypeArgument argument)
    {
        if (parameter.Type is null)
        {
            return Resolve((HirType)argument);
        }

        var wanted = Resolve(parameter.Type);
        if (argument is HirSize size)
        {
            return new ValueArgument(Value(owner, parameter, size));
        }

        if (argument is HirText text)
        {
            return new ValueArgument(Text(owner, parameter, text));
        }

        if (argument is not HirSizeOperation operation)
        {
            return Number(owner, parameter, wanted, (HirType)argument);
        }

        if (wanted is not IntegerType kind)
        {
            throw Refuse.At(_sink, argument.Span, $"`{owner}` takes a `{wanted}` for `{parameter.Name.Text}`, and `{Spans.Text(argument.Span)}` computes a number",
                $"Write a `{wanted}`, or a value parameter of it.", ErrorCodes.TypeArgumentKind);
        }

        var computed = ComputedSize.Of(Computed(owner, parameter, kind, operation), kind);
        if (computed is ComputedSize { Outside: true } refused)
        {
            throw Outside(argument, refused);
        }

        return computed;
    }

    /// <summary>
    /// The polynomial <paramref name="argument"/> computes as <paramref name="owner"/>'s <paramref name="parameter"/>,
    /// which takes a <paramref name="kind"/>: a size, a name of one, or an operation on two of those by `+`, `*` or `-`.
    /// A subtraction is the obligation that what it takes away is at most what it takes it from, held each time the
    /// type is resolved, where it is declared and at each instance: one known to fall below zero there is refused.
    /// </summary>
    private Polynomial Computed(string owner, HirTypeParameter parameter, IntegerType kind, HirTypeArgument argument) =>
        Computed(argument, size => Polynomial.Number(Value(owner, parameter, size)),
            named => ComputedSize.Required(Number(owner, parameter, kind, named)), natural: true);

    /// <summary>
    /// The one walk of a size a type or a bound computes: <paramref name="argument"/>, a size, which
    /// <paramref name="size"/> reads, a name of one, which <paramref name="name"/> reads, or an operation on two of those
    /// by `+`, `*` or `-`. Where <paramref name="natural"/>, as a type's sizes are, a subtraction known to fall below zero
    /// is refused.
    /// </summary>
    private Polynomial Computed(HirTypeArgument argument, Func<HirSize, Polynomial> size, Func<HirType, Polynomial> name, bool natural)
    {
        if (argument is HirSize written)
        {
            return size(written);
        }

        if (argument is not HirSizeOperation operation)
        {
            return name((HirType)argument);
        }

        var left = Computed(operation.Left, size, name, natural);
        var right = Computed(operation.Right, size, name, natural);
        if (operation.Operator.Is(Syntax.Plus))
        {
            return left.Plus(right);
        }

        if (operation.Operator.Is(Syntax.Times))
        {
            return left.Times(right);
        }

        var past = left.Plus(Polynomial.Number(1));
        if (natural && past.AtMost(right))
        {
            throw Below(operation, left, right);
        }

        return left.Minus(right);
    }

    /// <summary>The help of a size refused below zero.</summary>
    private const string NaturalHelp =
        "A size is a natural number: a subtraction stands only where what it takes away is at most what it takes it from.";

    /// <summary>The refusal of <paramref name="written"/>, which takes <paramref name="right"/> from <paramref name="left"/> and falls below zero.</summary>
    private ReportedRefusal Below(HirSizeOperation written, Polynomial left, Polynomial right)
    {
        var taken = right.ToString();
        if (right.Terms.Count > 1)
        {
            taken = $"({taken})";
        }

        return Refused(written, $"{left} - {taken}, which falls below zero", NaturalHelp, ErrorCodes.SizeBelowZero);
    }

    /// <summary>The refusal of <paramref name="written"/>, which computes <paramref name="refused"/>, a number its kind does not hold.</summary>
    private ReportedRefusal Outside(HirNode written, ComputedSize refused)
    {
        if (refused.Below)
        {
            return Refused(written, $"{refused.Value}, which falls below zero", NaturalHelp, ErrorCodes.SizeBelowZero);
        }

        var kind = refused.Kind;
        return Refused(written, $"{refused.Value}, past what a `{kind}` holds, {kind.Min} to {kind.Max}",
            "A size is a number of its value parameter's type: pass values whose numbers it holds.", ErrorCodes.SizePastItsType);
    }

    /// <summary>
    /// The refusal of <paramref name="written"/>, which is <paramref name="computed"/>: at the instance that makes it,
    /// naming the instance, or where it is written.
    /// </summary>
    private ReportedRefusal Refused(HirNode written, string computed, string help, string code)
    {
        var computes = $"`{Spans.Text(written.Span)}` is {computed}";
        if (_instantiation is { } instance)
        {
            return Refuse.At(_sink, instance.At, $"this makes {instance.Name()}, where {computes}", help, code);
        }

        return Refuse.At(_sink, written.Span, computes, help, code);
    }

    /// <summary>
    /// What <paramref name="written"/>, a name <see cref="OfKind"/> held to a number, stands for as
    /// <paramref name="owner"/>'s <paramref name="parameter"/>, which takes a <paramref name="wanted"/>: a value
    /// parameter of that type, the number an instance pins it to, or the number the constant it reads holds.
    /// </summary>
    private CkType Number(string owner, HirTypeParameter parameter, CkType wanted, HirType written)
    {
        var value = Bound(written, parameter)!;
        if (value is TypeParameter { Value: { } kind } && kind != wanted)
        {
            throw Refuse.At(_sink, written.Span,
                $"`{Spans.Text(written.Span)}` stands for a `{kind}`, and `{owner}` takes a `{wanted}` for `{parameter.Name.Text}`",
                $"Declare a value parameter of `{wanted}` for it, as `{Spans.Text(written.Span)}: {Spans.Text(parameter.Type!.Span)}`.", ErrorCodes.ValueOfTwoTypes);
        }

        return value;
    }

    /// <summary>
    /// The distinct type <paramref name="distinct"/> declares at <paramref name="arguments"/>, one number per value
    /// parameter, over its representation, a type a place may store, in which each value parameter stands for its
    /// number, as `n` of `newtype Name&lt;n: Size&gt; = String&lt;size: n&gt;`. It carries the representation where
    /// each value parameter stands for itself, which the newtype resolves once.
    /// </summary>
    public DistinctType Distinct(HirDistinct distinct, IReadOnlyList<CkType> arguments)
    {
        var standing = Standing(distinct);
        var representation = standing;
        if (distinct.Head.Generics is not null)
        {
            representation = Representation(distinct, arguments);
        }

        return new DistinctType(distinct.Name.Text, representation, arguments) { Declaration = distinct, Standing = standing };
    }

    /// <summary>
    /// The distinct type <paramref name="distinct"/> declares where each value parameter stands for itself, as
    /// `Price&lt;p&gt;` over `Decimal&lt;places: p&gt;`: every instance of it, which a derive is held at.
    /// </summary>
    public DistinctType Itself(HirDistinct distinct) => Distinct(distinct, StandingParameters(distinct));

    /// <summary>The representation of <paramref name="distinct"/> where each value parameter stands for its number among <paramref name="arguments"/>.</summary>
    private CkType Representation(HirDistinct distinct, IReadOnlyList<CkType> arguments)
    {
        var parameters = distinct.Head.Generics?.Parameters ?? [];
        var bound = new Dictionary<HirNode, CkType>();
        foreach (var (parameter, argument) in parameters.Zip(arguments))
        {
            bound[parameter] = argument;
        }

        return Binding(bound).ResolveStored(distinct.Representation);
    }

    /// <summary>
    /// The list <paramref name="written"/> names at <paramref name="type"/>, each argument in the place of its part:
    /// `List&lt;T&gt;`, a bare list, or `List&lt;T, size: size&gt;`.
    /// </summary>
    private CkType ResolveList(HirSpan type, IReadOnlyList<HirTypeArgument> written) =>
        Placed(ListType.ListName, _stdlib.Newtype(ListType.ListName)!.Head.Generics!.Parameters, written) switch
        {
            [HirType element] => new ListType(Resolve(element), null),
            [HirType element, var capacity] => new ListType(Resolve(element), Capacity(capacity)),
            [..] => throw Unknown(type),
        };

    /// <summary>
    /// The capacity <paramref name="capacity"/> writes for a list, a number of the type of the list's own value
    /// parameter, `Size`, as `Decimal&lt;places: places&gt;` takes one: a size, a value parameter of `Size`, which each
    /// instance pins, the number an alias's value parameter is bound to, the number a module constant holds, which
    /// `Size` must hold, or a size computed from those, as `n + m` of `List&lt;T, size: n + m&gt;`, which each instance
    /// computes.
    /// </summary>
    private CkType Capacity(HirTypeArgument capacity)
    {
        var size = Size(ListType.ListName);
        OfKind(ListType.ListName, size, capacity);
        return Argument(ListType.ListName, size, capacity);
    }

    /// <summary>The value parameter of the stdlib's newtype <paramref name="name"/>, its capacity, `size: Size`.</summary>
    private HirTypeParameter Size(string name) => _stdlib.Newtype(name)!.Head.Generics!.Parameters.Single(parameter => parameter.Type is not null);

    private ReportedRefusal Unknown(HirSpan type) =>
        Refuse.At(_sink, type, $"the type `{Spans.Text(type)}` is not known here", UnknownHelp, ErrorCodes.UnknownType);
}
