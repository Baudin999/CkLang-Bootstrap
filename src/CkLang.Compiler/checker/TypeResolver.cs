using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Turns a written type into a checked one: a declared record or data type, a scalar or an alias the stdlib declares, or
/// `List&lt;T, N&gt;` when the stdlib declares it, and `String&lt;N&gt;`, its name for `List&lt;byte, N&gt;`. An alias is transparent: `Int` is the `i64`
/// leaf, printed as `Int`. A generic data type at type arguments, `Option&lt;Int&gt;`, is a data type of its own, made
/// once per instantiation the first time it is named; inside it a type parameter names its argument. An instance at a
/// type parameter, `Option&lt;T&gt;` in a generic function, is made the same way, and each specialisation names its
/// concrete instance through <see cref="Instanced"/>, so it is never laid out itself. `Fn(Int) -&gt;
/// Bool`, the type of a lambda, is a function parameter's type alone.
/// </summary>
public sealed class TypeResolver
{
    private const string TypeArgumentWord = "type argument";

    private readonly IReadOnlyDictionary<string, CkType> _declared;
    private readonly IReadOnlyDictionary<string, Token> _declaredNames;
    private readonly IReadOnlyDictionary<string, DataDecl> _generic;
    private readonly StdlibTypes _stdlib;
    private readonly IReadOnlyDictionary<string, CkType> _bound;

    /// <summary>The name each type parameter of <see cref="_bound"/> is declared by, for <see cref="Bound"/>.</summary>
    private readonly IReadOnlyDictionary<string, Token> _parameters;
    private readonly HashSet<string> _expanding;
    private readonly List<CheckedData> _instances;
    private readonly Dictionary<DataType, CheckedData?> _instanced;
    private readonly Dictionary<string, DataType> _making;
    private readonly Dictionary<FnDecl, IReadOnlyList<Parameter>> _implemented;
    private readonly Dictionary<FnDecl, TypeResolver> _within = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The resolver of the program's records and data types, <paramref name="declared"/>, each written by the name
    /// <paramref name="declaredNames"/> holds, its generic data types and the stdlib's types; it notes each name it
    /// binds in <paramref name="bound"/>.
    /// </summary>
    public TypeResolver(IReadOnlyDictionary<string, CkType> declared, IReadOnlyDictionary<string, Token> declaredNames,
        IReadOnlyDictionary<string, DataDecl> generic, StdlibTypes stdlib, BoundNames bound)
        : this(declared, declaredNames, generic, stdlib, new Dictionary<string, CkType>(StringComparer.Ordinal), new Dictionary<string, Token>(StringComparer.Ordinal),
            new HashSet<string>(StringComparer.Ordinal), [], [], new(StringComparer.Ordinal), new(ReferenceEqualityComparer.Instance), bound)
    {
    }

    private TypeResolver(IReadOnlyDictionary<string, CkType> declared, IReadOnlyDictionary<string, Token> declaredNames,
        IReadOnlyDictionary<string, DataDecl> generic, StdlibTypes stdlib, IReadOnlyDictionary<string, CkType> bound,
        IReadOnlyDictionary<string, Token> parameters, HashSet<string> expanding, List<CheckedData> instances,
        Dictionary<DataType, CheckedData?> instanced, Dictionary<string, DataType> making,
        Dictionary<FnDecl, IReadOnlyList<Parameter>> implemented, BoundNames names)
    {
        _declared = declared;
        _declaredNames = declaredNames;
        _generic = generic;
        _stdlib = stdlib;
        _bound = bound;
        _parameters = parameters;
        Bound = names;
        _expanding = expanding;
        _instances = instances;
        _instanced = instanced;
        _making = making;
        _implemented = implemented;
    }

    /// <summary>
    /// Every instantiation of a generic data type at concrete types made so far, in the order they were first named. An
    /// instance at a type parameter is not among them: only its specialisations are laid out.
    /// </summary>
    public IReadOnlyList<CheckedData> Instances => _instances;

    /// <summary>Every name the checker bound, for the agreement leg alone.</summary>
    public BoundNames Bound { get; }

    public CkType Resolve(TypeRef type)
    {
        if (type.Function is not null)
        {
            throw new DiagnosticException(type.File, type.Span,
                $"`{type.File.Slice(type.Span)}` is the type of a lambda, which is passed straight into a call and never stored",
                "Only a function's parameter has a type `Fn(…) -> …`; pass the lambda to it, as in `count(n => n > 2, xs)`.");
        }

        var name = type.Name.Text;
        var arguments = type.Arguments?.Arguments ?? [];
        if (arguments.Count == 0 && _bound.GetValueOrDefault(name) is { } parameter)
        {
            Bound.Note(type.Name, _parameters[name]);
            return parameter;
        }

        if (arguments.Count == 0 && NamedOrAlias(name) is { } named)
        {
            Bound.Note(type.Name, _declaredNames.GetValueOrDefault(name) ?? _stdlib.LeafName(name) ?? _stdlib.Alias(name)!.Name);
            return named;
        }

        if (_generic.TryGetValue(name, out var data))
        {
            Bound.Note(type.Name, data.Name);
            var instance = Arguments(type, data, arguments);
            return _making.TryGetValue(name, out var making) && !making.Arguments.SequenceEqual(instance)
                ? throw new DiagnosticException(type.File, type.Span,
                    $"`{type.File.Slice(type.Span)}` names `{name}` inside `{making}` at other type arguments, so each instance holds a new one and they never end",
                    "A data type cannot contain itself, at any type arguments, directly or through another type or a list.")
                : Instance(data, instance);
        }

        if (name is ListType.StringName or ListType.ListName && _stdlib.Newtype(name) is { } newtype)
        {
            Bound.Note(type.Name, newtype.Name);
            return name == ListType.StringName ? ResolveString(type, arguments) : ResolveList(type, arguments);
        }

        throw Unknown(type);
    }

    /// <summary>
    /// The type, or null when it names a float leaf, which this compiler does not load. Any other type that does not
    /// resolve is an error, reported where it is written.
    /// </summary>
    public CkType? ResolveIfLoaded(TypeRef type) => _stdlib.Unloaded(type.Name.Text) ? null : Resolve(type);

    /// <summary>A type a `let` or a record field stores, which must carry every list's capacity.</summary>
    public CkType ResolveStored(TypeRef type)
    {
        var resolved = Resolve(type);
        return !SizedTypes.Includes(resolved)
            ? throw new DiagnosticException(type.File, type.Span,
                $"`{resolved}` has no capacity, so it cannot be stored",
                "Write the most elements it may hold, as in `List<Int, 8>`.")
            : resolved;
    }

    /// <summary>
    /// The type of a function's parameter: one a `let` may store, or `Fn(Int) -&gt; Bool`, whose parameter and result
    /// types each are.
    /// </summary>
    public CkType ResolveParameter(TypeRef type) =>
        type.Function is { } function
            ? new FnType([.. function.Parameters.Select(parameter => ResolveStored(parameter.Type!))], ResolveStored(function.Result))
            : ResolveStored(type);

    /// <summary>
    /// Whether a type of this name is declared, a record or data type of the program, a type of the stdlib, or a type
    /// parameter this resolver binds.
    /// </summary>
    public bool Declares(string name) =>
        _bound.ContainsKey(name) || _declared.ContainsKey(name) || _generic.ContainsKey(name) || _stdlib.Declares(name);

    /// <summary>The generic data type of this name, as `Option`, or null.</summary>
    public DataDecl? Generic(string name) => _generic.GetValueOrDefault(name);

    /// <summary>
    /// <paramref name="data"/> at <paramref name="arguments"/>, one per type parameter, as `Option&lt;Int&gt;` or
    /// `Option&lt;T&gt;`: a data type whose variants are made once, the first time it is named, so it is recorded before
    /// they are. A data type met again while its variants are made holds itself, which layout refuses.
    /// </summary>
    public DataType Instance(DataDecl data, IReadOnlyList<CkType> arguments)
    {
        var type = new DataType(data.Name.Text, arguments);
        if (!_instanced.TryAdd(type, null))
        {
            return type;
        }

        var bound = data.Generics!.Parameters.Zip(arguments)
            .ToDictionary(pair => pair.First.Name.Text, pair => pair.Second, StringComparer.Ordinal);
        _making[data.Name.Text] = type;
        CheckedData made;
        try
        {
            made = _instanced[type] = RecordDeclarations.Resolve(data, type, Binding(bound, data.Generics.Parameters));
        }
        finally
        {
            _making.Remove(data.Name.Text);
        }

        if (!arguments.Any(Substitution.Holds))
        {
            _instances.Add(made);
        }

        return type;
    }

    /// <summary>
    /// The instance <paramref name="type"/> names, made by <see cref="Instance"/> when no type named it before, as a
    /// specialisation names `Option&lt;i64&gt;` for `Option&lt;T&gt;`; null when it is no instance of a generic data type.
    /// </summary>
    public CheckedData? Instanced(DataType type) =>
        _instanced.TryGetValue(type, out var made) ? made
        : _generic.TryGetValue(type.Declared, out var data) && type.Arguments.Count > 0
            ? _instanced.GetValueOrDefault(Instance(data, type.Arguments)) : null;

    /// <summary>
    /// This resolver for the fields of <paramref name="variant"/>: they name the type parameters it lists, which its
    /// declaration checked are its data type's.
    /// </summary>
    public TypeResolver For(RecordDecl variant)
    {
        var listed = variant.Generics?.Parameters ?? [];
        return Binding(listed.ToDictionary(parameter => parameter.Name.Text, parameter => _bound[parameter.Name.Text], StringComparer.Ordinal),
            listed.ToDictionary(parameter => parameter.Name.Text, parameter => _parameters[parameter.Name.Text], StringComparer.Ordinal));
    }

    /// <summary>
    /// This resolver for the signature and body of <paramref name="fn"/>, in which each of its type parameters names
    /// itself, with what its guard gives: the floor types it lists, or the traits of <paramref name="declared"/>, the
    /// roster's, it names. The roster keys its impls with this resolver, so a guard resolves only once the roster
    /// exists. It is made once per function, so its signature and its body name the same type parameters. A function
    /// without generics reads its types with this resolver.
    /// </summary>
    public TypeResolver Within(FnDecl fn, IReadOnlyDictionary<string, TraitDecl> declared)
    {
        if (_within.TryGetValue(fn, out var within))
        {
            return within;
        }

        var generics = TypeParameters(fn);
        RequireTypeParameters(fn.Name.Text, generics, $"fn {fn.Name.Text}<T>(value: T)");
        var guards = Guards(fn, generics, declared);
        return _within[fn] = generics.Count == 0 ? this : Binding(fn, generics, guards);
    }

    /// <summary>
    /// This resolver for the key of <paramref name="impl"/>, `Describe&lt;Option&lt;T&gt;&gt;` of `impl&lt;T&gt;`, in which
    /// each of the impl's type parameters names itself, unguarded, whether or not the impl writes a method.
    /// </summary>
    public TypeResolver Within(ImplDecl impl)
    {
        if (impl.Generics is not { Parameters: var generics })
        {
            return this;
        }

        var trait = impl.Trait.Name.Text;
        RequireTypeParameters(impl.Written, generics, $"impl<T> {trait}<Option<T>>");
        return Binding(impl, generics, []);
    }

    /// <summary>Records that each method of <paramref name="impl"/> takes the impl's type parameters as its own.</summary>
    public void Implements(ImplDecl impl)
    {
        if (impl.Generics is not { Parameters: var generics })
        {
            return;
        }

        foreach (var method in impl.Methods)
        {
            _implemented[method] = generics;
        }
    }

    /// <summary>The type parameters <paramref name="fn"/> takes: its own, as `T` of `fn id&lt;T&gt;`, or its impl's, as `T` of `impl&lt;T&gt;`.</summary>
    public IReadOnlyList<Parameter> TypeParameters(FnDecl fn) => fn.Signature.Generics?.Parameters ?? _implemented.GetValueOrDefault(fn) ?? [];

    /// <summary>
    /// This resolver with each of <paramref name="generics"/>, which <paramref name="owner"/> declares, naming a type
    /// parameter of its own, with what <paramref name="guards"/> gives it.
    /// </summary>
    private TypeResolver Binding(Item owner, IReadOnlyList<Parameter> generics, Dictionary<string, TypeGuard> guards)
    {
        var bound = new Dictionary<string, CkType>(StringComparer.Ordinal);
        foreach (var (parameter, index) in generics.Select((parameter, index) => (parameter, index)))
        {
            var made = new TypeParameter(owner, index, generics.Count, parameter.Name.Text, guards.GetValueOrDefault(parameter.Name.Text, TypeGuard.None));
            if (!bound.TryAdd(parameter.Name.Text, made))
            {
                throw new DiagnosticException(parameter.File, parameter.Name.Span,
                    $"`{made.OwnerName}` declares the type parameter `{parameter.Name.Text}` twice", "Give each type parameter its own name.");
            }
        }

        return Binding(bound, generics);
    }

    /// <summary>This resolver inside type arms, where each type parameter <paramref name="narrowing"/> narrows names its member.</summary>
    public TypeResolver Narrowed(Substitution narrowing) =>
        Binding(_bound.ToDictionary(pair => pair.Key, pair => pair.Value.Accept(narrowing), StringComparer.Ordinal), _parameters);

    /// <summary>This resolver for a method of <paramref name="trait"/>, whose one type parameter names <paramref name="at"/>.</summary>
    public TypeResolver Applying(TraitDecl trait, CkType at)
    {
        var parameter = trait.Generics!.Parameters[0];
        return Binding(new Dictionary<string, CkType>(StringComparer.Ordinal) { [parameter.Name.Text] = at }, [parameter]);
    }

    /// <summary>
    /// The type parameter <paramref name="guard"/>, the guard of a match arm's `where`, tests, and the narrower guard that decides
    /// it, read as a function's guard is: the type parameter is one this resolver binds, guarded or not.
    /// </summary>
    public (TypeParameter Parameter, TypeGuard Narrower) Test(Guard guard, IReadOnlyDictionary<string, TraitDecl> declared) =>
        _bound.GetValueOrDefault(guard.Name.Text) is TypeParameter parameter
            ? (parameter, Gives(Guarded(guard, _parameters[guard.Name.Text]), declared))
            : throw new DiagnosticException(guard.File, guard.Name.Span, $"`{guard.Name.Text}` is no type parameter here, so an arm cannot test it",
                "Test a type parameter of the function or of its impl, as in `| Some(t) where T is Area =>`.", code: ErrorCodes.UnknownType);

    /// <summary>
    /// What each guard of <paramref name="fn"/>'s `where` gives, by its type parameter. A guard names a type parameter
    /// of the function, and guards each at most once.
    /// </summary>
    private Dictionary<string, TypeGuard> Guards(FnDecl fn, IReadOnlyList<Parameter> generics, IReadOnlyDictionary<string, TraitDecl> declared)
    {
        var guards = new Dictionary<string, TypeGuard>(StringComparer.Ordinal);
        foreach (var guard in fn.Signature.Where?.Guards ?? [])
        {
            var name = guard.Name;
            var guarded = generics.FirstOrDefault(parameter => parameter.Name.Text == name.Text)
                ?? throw new DiagnosticException(guard.File, name.Span, $"`{name.Text}` is no type parameter of `{fn.Name.Text}`, so it takes no guard",
                    $"Guard a type parameter `{fn.Name.Text}` declares, as in `where T is i32 or i64`.", code: ErrorCodes.UnknownType);
            Guarded(guard, guarded.Name);

            if (!guards.TryAdd(name.Text, Gives(guard, declared)))
            {
                throw new DiagnosticException(guard.File, name.Span, $"`{fn.Name.Text}` guards `{name.Text}` twice",
                    $"Join every type `{name.Text}` may take in one guard with `or`.");
            }
        }

        return guards;
    }

    /// <summary>Notes the name of <paramref name="guard"/> bound to <paramref name="parameter"/>, the type parameter it guards, and answers the guard.</summary>
    private Guard Guarded(Guard guard, Token parameter)
    {
        Bound.Note(guard.Name, parameter);
        return guard;
    }

    /// <summary>
    /// What <paramref name="guard"/> gives: the floor types it joins with `or`, or the traits of <paramref name="declared"/>
    /// it joins with `and` or with `or`, one word throughout, each once, or a bare generic, `List` or `Option`, alone. Its first entry
    /// decides floor types or traits, and a guard of both is a later slice.
    /// </summary>
    private TypeGuard Gives(Guard guard, IReadOnlyDictionary<string, TraitDecl> declared)
    {
        if (guard.Types.Select(entry => (Written: entry.Type, Bare: BareGeneric(entry.Type))).FirstOrDefault(entry => entry.Bare is not null)
            is ({ } generic, { } bare))
        {
            return guard.Types.Count == 1 ? bare : throw new DiagnosticException(generic.File, generic.Span,
                $"the guard of `{guard.Name.Text}` joins the bare `{bare.Generic}` with more, and a bare generic guard stands alone so far",
                $"Guard `{guard.Name.Text}` with `{bare.Generic}` alone, as in `where {guard.Name.Text} is {bare.Generic}`.");
        }

        var trait = declared.ContainsKey(guard.Types[0].Type.Name.Text);
        var word = !trait ? Syntax.Or : guard.Types.Count > 1 ? guard.Types[1].Joiner!.Text : Syntax.And;
        var members = new List<CkType>();
        var traits = new List<TraitDecl>();
        foreach (var (joiner, written) in guard.Types)
        {
            RequireKind(guard, written, declared, trait);
            if (joiner is not null && joiner.Text != word)
            {
                throw trait
                    ? new DiagnosticException(guard.File, joiner.Span,
                        $"this guard joins its traits with `{word}`, and `and` and `or` in one guard are not delivered yet",
                        $"Join every trait of the guard with one word, as in `where T is Area {word} Sides`.")
                    : new DiagnosticException(guard.File, joiner.Span,
                        $"`and` joins traits in a guard, and `{written.Name.Text}` is no trait: a type is never two floor types at once",
                        "Join the floor types a type parameter may take with `or`, as in `where T is i32 or i64`.");
            }

            if (trait)
            {
                Bound.Note(written.Name, declared[written.Name.Text].Name);
                traits.Add(Trait(guard, written, declared[written.Name.Text], traits));
            }
            else
            {
                members.Add(Member(guard, written, members));
            }
        }

        return !trait ? new UnionGuard(members) : word == Syntax.Or ? new EitherGuard(traits) : new GivingGuard(traits);
    }

    /// <summary>
    /// The guard of every instance of the generic <paramref name="written"/> names bare, `List` or a generic data type
    /// as `Option`, or null when it names none.
    /// </summary>
    private InstancesGuard? BareGeneric(TypeRef written)
    {
        var name = written.Name.Text;
        if (written.Arguments is not null || written.Function is not null || _bound.ContainsKey(name))
        {
            return null;
        }

        if (_generic.TryGetValue(name, out var data))
        {
            Bound.Note(written.Name, data.Name);
            return new InstancesGuard(name, DataType.Applied(name, data.Generics!.Parameters.Select(_ => "i64")));
        }

        if (name == ListType.ListName && _stdlib.Newtype(name) is { } list)
        {
            Bound.Note(written.Name, list.Name);
            return InstancesGuard.Lists;
        }

        return null;
    }

    /// <summary>The floor type <paramref name="written"/> in <paramref name="guard"/>, a Floor leaf the guard lists once.</summary>
    private CkType Member(Guard guard, TypeRef written, List<CkType> members)
    {
        var member = Resolve(written);
        if (!_stdlib.IsLeaf(member))
        {
            throw new DiagnosticException(written.File, written.Span,
                $"`{member}` is no floor type, and a guard lists floor types so far",
                "Guard with floor types joined by `or`, as in `where T is i32 or i64`; other guards are the next vertical.");
        }

        return !members.Contains(member) ? member : throw new DiagnosticException(written.File, written.Span,
            $"the guard of `{guard.Name.Text}` lists `{member}` twice", "List each type once; an alias is the type it names.");
    }

    /// <summary>
    /// The trait <paramref name="written"/> names in <paramref name="guard"/>, once, of one type parameter: `T is Area`
    /// asks for the one application `Area&lt;T&gt;`. A trait of several is guarded by its application, as in
    /// `T is Add&lt;T, T, T&gt;`, which is not delivered yet.
    /// </summary>
    private static TraitDecl Trait(Guard guard, TypeRef written, TraitDecl trait, List<TraitDecl> traits)
    {
        if (written.Arguments is { } arguments)
        {
            throw new DiagnosticException(written.File, arguments.Span,
                $"a guard of the application `{written.File.Slice(written.Span)}` is not delivered yet: a guard names a trait of one type parameter bare so far",
                $"Guard with a trait of one type parameter, as in `where {guard.Name.Text} is {(trait.Generics?.Parameters.Count == 1 ? trait.Name.Text : "Area")}`.");
        }

        var arity = trait.Generics?.Parameters.Count ?? 0;
        if (arity != 1)
        {
            throw new DiagnosticException(written.File, written.Span,
                $"`{trait.Name.Text}` takes {Plural.Of(arity, "type parameter")}, and a guard names a trait of one alone so far: not delivered yet",
                "Guard with a trait of one type parameter, as `Area` in `trait Area<T>`.");
        }

        return !traits.Contains(trait) ? trait : throw new DiagnosticException(written.File, written.Span,
            $"the guard of `{guard.Name.Text}` names `{trait.Name.Text}` twice", "Name each trait once.");
    }

    /// <summary>
    /// <paramref name="written"/> names a trait when <paramref name="trait"/> is true, else a type: a name that is
    /// neither is unknown, and a guard of both is a later slice.
    /// </summary>
    private void RequireKind(Guard guard, TypeRef written, IReadOnlyDictionary<string, TraitDecl> declared, bool trait)
    {
        var name = written.Name.Text;
        var named = declared.ContainsKey(name);
        if (!named && !Declares(name))
        {
            throw new DiagnosticException(written.File, written.Span, $"`{name}` is no trait and no type",
                "Guard with a trait the program or the stdlib declares, or with floor types.", code: ErrorCodes.UnknownType);
        }

        if (named != trait)
        {
            throw new DiagnosticException(written.File, written.Span,
                $"the guard of `{guard.Name.Text}` mixes floor types and traits, and `{name}` is {(named ? "a trait" : "no trait")}: not delivered yet",
                "Guard with floor types joined by `or`, as in `where T is i32 or i64`, or with traits joined by `and`, as in `where T is Area and Sides`.");
        }
    }

    /// <summary>
    /// Each of <paramref name="generics"/>, which <paramref name="owner"/> declares, is a type parameter: a value
    /// parameter, as `n: Int`, is not delivered yet, and <paramref name="example"/> shows the form that is.
    /// </summary>
    private static void RequireTypeParameters(string owner, IReadOnlyList<Parameter> generics, string example)
    {
        if (generics.FirstOrDefault(parameter => parameter.Type is not null) is { } value)
        {
            throw new DiagnosticException(value.File, value.Span,
                $"`{owner}` declares the value parameter `{value.Name.Text}`, which is not delivered yet",
                $"Declare type parameters alone, as in `{example}`.");
        }
    }

    /// <summary>This resolver with <paramref name="bound"/> its type parameters, each declared by one of <paramref name="declared"/>.</summary>
    private TypeResolver Binding(IReadOnlyDictionary<string, CkType> bound, IReadOnlyList<Parameter> declared) =>
        Binding(bound, declared.ToDictionary(parameter => parameter.Name.Text, parameter => parameter.Name, StringComparer.Ordinal));

    private TypeResolver Binding(IReadOnlyDictionary<string, CkType> bound, IReadOnlyDictionary<string, Token> parameters) =>
        new(_declared, _declaredNames, _generic, _stdlib, bound, parameters, _expanding, _instances, _instanced, _making, _implemented, Bound);

    /// <summary>The type arguments of a generic data type: one stored type per type parameter.</summary>
    private List<CkType> Arguments(TypeRef type, DataDecl data, IReadOnlyList<TypeArgument> arguments)
    {
        var parameters = data.Generics!.Parameters;
        RequireTypeParameters(data.Name.Text, parameters, "data Option<T>");

        if (arguments.Count != parameters.Count)
        {
            throw new DiagnosticException(type.File, type.Span,
                $"`{data.Name.Text}` takes {Plural.Of(parameters.Count, TypeArgumentWord)}, found {arguments.Count}",
                $"Write one type per type parameter, as in `{DataType.Applied(data.Name.Text, parameters.Select(parameter => parameter.Name.Text))}`.",
                code: ErrorCodes.TypeArity);
        }

        return [.. arguments.Select(argument => argument.Type is { } written ? ResolveStored(written)
            : throw new DiagnosticException(argument.File, argument.Span, $"`{data.Name.Text}` takes a type here, not a size",
                "Write a type, as in `Option<Int>`."))];
    }

    /// <summary>A type the stdlib must declare by name, such as `Int`, the type an integer literal takes.</summary>
    public CkType Required(string name, SourceFile where) =>
        NamedOrAlias(name) ?? throw new DiagnosticException(where.File, where.Module.Name.Span,
            $"no stdlib unit declares the type `{name}`", $"Declare `{name}` in Floor.ckh or Types.ck.",
            code: ErrorCodes.UnknownType);

    /// <summary>A declared record or data type or a Floor leaf by its name, else the alias of that name expanded, else null.</summary>
    private CkType? NamedOrAlias(string name) =>
        _declared.GetValueOrDefault(name) ?? _stdlib.Leaf(name) ?? (_stdlib.Alias(name) is { } alias ? Expand(alias) : null);

    private CkType Expand(AliasDecl alias)
    {
        if (!_expanding.Add(alias.Name.Text))
        {
            throw new DiagnosticException(alias.File, alias.Name.Span, $"the alias `{alias.Name.Text}` names itself",
                "An alias names another type.");
        }

        try
        {
            var target = Resolve(alias.Target);
            return target.Accept(new Aliased(alias.Name.Text));
        }
        finally
        {
            _expanding.Remove(alias.Name.Text);
        }
    }

    private CkType ResolveString(TypeRef type, IReadOnlyList<TypeArgument> arguments) => arguments switch
    {
        [{ Size: { } size }] => new ListType(Text(type), Capacity(type, size), ListType.StringName),
        [..] => throw Unknown(type),
    };

    /// <summary>The leaf a string holds, which Floor.ckh must declare.</summary>
    private CkType Text(TypeRef type) =>
        _stdlib.Leaf(ListType.TextElement) ?? throw new DiagnosticException(type.File, type.Span,
            $"`{ListType.StringName}` holds `{ListType.TextElement}`, which no stdlib unit declares",
            $"Declare the leaf `{ListType.TextElement}` in Floor.ckh.", code: ErrorCodes.UnknownType);

    private CkType ResolveList(TypeRef type, IReadOnlyList<TypeArgument> arguments) => arguments switch
    {
        [{ Type: { } element }] => new ListType(Resolve(element), null),
        [{ Type: { } element }, { Size: { } size }] => new ListType(Resolve(element), Capacity(type, size)),
        [..] => throw Unknown(type),
    };

    private static int Capacity(TypeRef type, Token size) =>
        IntegerLiterals.TryReadSize(size, out var capacity)
            ? capacity
            : throw new DiagnosticException(type.File, size.Span, $"the capacity `{size.Text}` is not a positive size",
                "Write how many elements it may hold, a number from 1 up.");

    private static DiagnosticException Unknown(TypeRef type) =>
        new DiagnosticException(type.File, type.Span, $"the type `{type.File.Slice(type.Span)}` is not known here",
            "This compiler knows the integer leaves and Bool of Floor.ckh, the aliases of the stdlib, String<N>, List<T, N> and the records and data types you declare so far.",
            code: ErrorCodes.UnknownType);

    /// <summary>
    /// An alias's target under the alias's name: an integer or a list prints the name it was written as, and a type of
    /// any other kind keeps its own.
    /// </summary>
    private sealed class Aliased(string name) : ICkTypeVisitor<CkType>
    {
        public CkType VisitInteger(IntegerType integer) => integer with { Name = name };

        public CkType VisitBool(BoolType truth) => truth;

        public CkType VisitList(ListType list) => list with { Name = name };

        public CkType VisitRecord(RecordType record) => record;

        public CkType VisitData(DataType data) => data;

        public CkType VisitFn(FnType fn) => fn;

        public CkType VisitParameter(TypeParameter parameter) => parameter;
    }
}
