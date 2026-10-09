using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The traits, impls and Floor leaves of the stdlib and the program, one roster for both. It checks on load that every
/// operator names a trait that declares its method, that String and List compose only declared traits, that each impl
/// matches its trait, and that no two impls hold one key: the trait at the same types, where an alias is the type it
/// names. A generic impl, `impl&lt;T&gt; Describe&lt;Option&lt;T&gt;&gt;`, holds the key of every instance it covers, so a
/// concrete impl at one of them is a second impl of that key; one at a bare type parameter, which would cover every
/// type, is refused.
/// </summary>
public sealed class TraitRoster
{
    private const string Separator = ", ";

    private readonly Dictionary<string, TraitDecl> _traits = new(StringComparer.Ordinal);
    private readonly Dictionary<string, FnDecl> _leaves = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<TraitDecl>> _over = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Impls> _byTrait = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Answers> _byMethod = new(StringComparer.Ordinal);
    private readonly HashSet<ImplDecl> _program = [];
    private readonly TypeResolver _resolver;

    private TraitRoster(IReadOnlyList<SourceFile> stdlib, IReadOnlyList<SourceFile> program, TypeResolver resolver)
    {
        _resolver = resolver;
        IReadOnlyList<SourceFile> units = [.. stdlib, .. program];
        foreach (var trait in units.SelectMany(unit => unit.Kinds.Traits))
        {
            Declare(trait);
        }

        foreach (var leaf in stdlib.Where(unit => unit.Module.Name.Text == Syntax.FloorModule).SelectMany(unit => unit.Kinds.Fns))
        {
            _leaves[leaf.Name.Text] = leaf;
        }

        _program.UnionWith(program.SelectMany(unit => unit.Kinds.Impls));
        foreach (var impl in units.SelectMany(unit => unit.Kinds.Impls))
        {
            Add(impl);
        }
    }

    /// <summary>
    /// The roster of the <paramref name="stdlib"/> and <paramref name="program"/> units, whose operators
    /// <paramref name="operators"/> maps by glyph and fixity.
    /// </summary>
    public static TraitRoster Of(IReadOnlyList<SourceFile> stdlib, IReadOnlyList<SourceFile> program, StdlibTypes types,
        OperatorTable operators, TypeResolver resolver)
    {
        var roster = new TraitRoster(stdlib, program, resolver);
        foreach (var declaration in operators.Declarations)
        {
            roster.RequireMethod(declaration);
        }

        foreach (var name in new[] { ListType.StringName, ListType.ListName })
        {
            roster.RequireComposed(types.Newtype(name));
        }

        return roster;
    }

    /// <summary>The Floor leaf of this name as Floor.ckh declares it, or null.</summary>
    public FnDecl? Leaf(string name) => _leaves.GetValueOrDefault(name);

    public bool Declares(string trait) => _traits.ContainsKey(trait);

    /// <summary>Every trait, by its name.</summary>
    public IReadOnlyDictionary<string, TraitDecl> Traits => _traits;

    /// <summary>Whether <paramref name="trait"/> is the declaration this roster holds under its name.</summary>
    public bool Holds(TraitDecl trait) => _traits.GetValueOrDefault(trait.Name.Text) == trait;

    /// <summary>Whether a program unit declares <paramref name="impl"/>, so the checker read its methods' bodies.</summary>
    public bool InProgram(ImplDecl impl) => _program.Contains(impl);

    /// <summary>The impl of <paramref name="trait"/> at <paramref name="arguments"/>, or null.</summary>
    public ImplDecl? Impl(string trait, TypeArguments arguments) => _byTrait.GetValueOrDefault(trait)?.Held(Key(arguments, _resolver));

    /// <summary>The impl of <paramref name="trait"/>, a trait of one type parameter, at <paramref name="at"/>, or null.</summary>
    public ImplDecl? Impl(string trait, CkType at) => _byTrait.GetValueOrDefault(trait)?.Held([at]);

    /// <summary>
    /// Each trait of one type parameter an impl gives every instance of the generic data type <paramref name="generic"/>
    /// names, as `impl&lt;T&gt; Describe&lt;Option&lt;T&gt;&gt;` gives `Describe` to every `Option&lt;…&gt;`.
    /// </summary>
    public IEnumerable<TraitDecl> Over(string generic) => _over.GetValueOrDefault(generic) ?? [];

    /// <summary>The type parameters <paramref name="fn"/> takes, its own or, for a method, its impl's.</summary>
    public IReadOnlyList<Parameter> TypeParameters(FnDecl fn) => _resolver.TypeParameters(fn);

    /// <summary>The resolver of <paramref name="method"/>'s types, which binds the type parameters of a generic impl as its own.</summary>
    private TypeResolver Within(FnDecl method) => TypeParameters(method).Count > 0 ? _resolver.Within(method, _traits) : _resolver;

    /// <summary>
    /// The one impl method named <paramref name="method"/>, of <paramref name="trait"/> or of any trait when it is
    /// null, whose leading parameters take <paramref name="takes"/>, or null when none does. Several are ambiguous,
    /// refused at <paramref name="at"/>.
    /// </summary>
    public (ImplDecl Impl, FnDecl Method)? Method(string? trait, string method, IReadOnlyList<CkType> takes, SourceText file, Token at)
    {
        (ImplDecl Impl, FnDecl Method)? first = null;
        List<(ImplDecl Impl, FnDecl Method)>? found = null;
        foreach (var answer in _byMethod.GetValueOrDefault(method)?.Taking(takes) ?? [])
        {
            if ((trait is null || answer.Impl.Trait.Name.Text == trait) && answer.Takes(takes))
            {
                if (first is { } earlier)
                {
                    (found ??= [earlier]).Add((answer.Impl, answer.Method));
                }

                first ??= (answer.Impl, answer.Method);
            }
        }

        if (found is null)
        {
            return first;
        }

        var impls = found.Select(candidate => candidate.Impl.File.Slice(candidate.Impl.Trait.Span)).Order(StringComparer.Ordinal).ToList();
        throw new DiagnosticException(file, at.Span,
            $"method `{method}` is ambiguous: declared by {string.Join(Separator, impls)}",
            $"Name the impl by its type to choose, as in `{impls[0]}::{method}(…)`.", code: ErrorCodes.AmbiguousMethod);
    }

    /// <summary>What a key compares: each type <paramref name="resolver"/> resolves, a float leaf by its name, and a size by its digits.</summary>
    private static List<object?> Key(TypeArguments? arguments, TypeResolver resolver) =>
        [.. arguments?.Arguments.Select(argument => argument.Type is { } type ? (object?)resolver.ResolveIfLoaded(type) ?? type.Name.Text : argument.Size?.Text) ?? []];

    private void Declare(TraitDecl trait)
    {
        if (!_traits.TryAdd(trait.Name.Text, trait))
        {
            throw new DiagnosticException(trait.File, trait.Name.Span, $"the trait `{trait.Name.Text}` is already declared",
                "Give the trait its own name.");
        }
    }

    private void Add(ImplDecl impl)
    {
        var name = impl.Trait.Name.Text;
        var trait = _traits.GetValueOrDefault(name) ?? throw new DiagnosticException(impl.File, impl.Trait.Name.Span,
            $"`{name}` is no trait", "Implement a trait the program or the stdlib declares.");
        _resolver.Implements(impl);
        ImplSignatures.Require(impl, trait, Within);
        var key = Key(impl.Trait.Arguments, _resolver.Within(impl));
        if (key.FirstOrDefault(type => type is TypeParameter) is TypeParameter blanket)
        {
            throw new DiagnosticException(impl.File, impl.Trait.Span,
                $"`{impl.File.Slice(impl.Trait.Span)}` is at the bare type parameter `{blanket}`, which would give `{name}` to every type: a blanket impl is not delivered",
                $"Implement `{name}` at named types, or at every instance of a generic type, as in `impl<{blanket}> {name}<Option<{blanket}>>`.");
        }

        var generic = Impls.Generic(key);
        var impls = _byTrait.TryGetValue(name, out var held) ? held : _byTrait[name] = new Impls();
        if (impls.Clash(key, generic) is { } earlier)
        {
            var written = impl.File.Slice(impl.Trait.Span);
            var already = impl.Generics is not null && earlier.Generics is null
                ? $"`{written}` covers `{earlier.File.Slice(earlier.Trait.Span)}`, which is already implemented"
                : $"`{written}` is already implemented";
            throw new DiagnosticException(impl.File, impl.Trait.Span, $"{already}; one impl answers each trait at each type",
                "Remove this impl, or implement the trait at another type.", code: ErrorCodes.DuplicateImpl);
        }

        impls.Add(new Keyed(impl, key, generic));
        if (key is [DataType { Arguments: var arguments } data] && arguments.All(argument => argument is TypeParameter)
            && arguments.Distinct().Count() == arguments.Count)
        {
            (_over.TryGetValue(data.Declared, out var traits) ? traits : _over[data.Declared] = []).Add(trait);
        }

        foreach (var method in impl.Methods)
        {
            var resolver = Within(method);
            var answer = Answer.Of(impl, method, [.. method.Signature.Parameters.Parameters.Select(parameter => parameter.Type is { } written ? resolver.ResolveIfLoaded(written) : null)]);
            (_byMethod.TryGetValue(method.Name.Text, out var answers) ? answers : _byMethod[method.Name.Text] = new Answers()).Add(answer);
        }
    }

    private void RequireMethod(OperatorDecl declaration)
    {
        if (declaration.Trait is not { } trait || declaration.Method is not { } method)
        {
            return;
        }

        var declared = _traits.GetValueOrDefault(trait.Text) ?? throw new DiagnosticException(declaration.File, trait.Span,
            $"the operator `{declaration.Glyph}` names the trait `{trait.Text}`, which no stdlib unit declares",
            "Declare the trait in Prelude.ck, or name a declared one.");
        if (!declared.Methods.Any(declaredMethod => declaredMethod.Name.Text == method.Text))
        {
            throw new DiagnosticException(declaration.File, method.Span,
                $"the trait `{trait.Text}` declares no method `{method.Text}`", "Call a method the trait declares.");
        }
    }

    private void RequireComposed(NewtypeDecl? newtype)
    {
        var composed = newtype?.Composes.Traits.Select(trait => trait.Type!.Name) ?? [];
        foreach (var trait in composed.Where(trait => !_traits.ContainsKey(trait.Text)))
        {
            throw new DiagnosticException(newtype!.File, trait.Span,
                $"`{newtype.Name.Text}` composes `{trait.Text}`, which no stdlib unit declares", "Compose a declared trait.",
                code: ErrorCodes.UnknownComposedTrait);
        }
    }

    /// <summary>An impl held under its trait, with its key, and whether the key holds a type parameter, which only <see cref="Impls.Covers"/> matches.</summary>
    private sealed record Keyed(ImplDecl Impl, IReadOnlyList<object?> Key, bool Generic);

    /// <summary>
    /// The impls of one trait in declaration order, a concrete key found by its types' own equality and a generic one by
    /// whether it covers the key.
    /// </summary>
    private sealed class Impls
    {
        private readonly List<Keyed> _all = [];
        private readonly List<Keyed> _generic = [];
        private readonly Dictionary<IReadOnlyList<object?>, ImplDecl> _concrete = new(KeyEquality.Instance);

        public void Add(Keyed held)
        {
            _all.Add(held);
            if (held.Generic)
            {
                _generic.Add(held);
            }
            else
            {
                _concrete.Add(held.Key, held.Impl);
            }
        }

        /// <summary>Whether <paramref name="key"/> holds a type parameter, so it equals no concrete key.</summary>
        public static bool Generic(IReadOnlyList<object?> key) => key.Any(part => part is CkType type && Substitution.Reached(type) is not null);

        /// <summary>
        /// The impl held at <paramref name="key"/>. A concrete impl equal to it and a generic one covering it never both
        /// exist, since the later of them would clash with the earlier.
        /// </summary>
        public ImplDecl? Held(IReadOnlyList<object?> key) =>
            (Generic(key) ? null : _concrete.GetValueOrDefault(key)) ?? _generic.FirstOrDefault(held => Covers(held.Key, key))?.Impl;

        /// <summary>
        /// The earliest impl a new <paramref name="key"/> clashes with: one covers the other. A concrete key covers only
        /// its equal, so it is held or covered by a generic key; a generic key is compared with every key.
        /// </summary>
        public ImplDecl? Clash(IReadOnlyList<object?> key, bool generic) =>
            generic ? _all.FirstOrDefault(held => Covers(held.Key, key) || Covers(key, held.Key))?.Impl : Held(key);

        /// <summary>
        /// Whether the key <paramref name="general"/> covers <paramref name="key"/>: each type of it covers the type at its
        /// place, as `Option&lt;T&gt;` covers `Option&lt;i64&gt;`, and anything else is equal.
        /// </summary>
        public static bool Covers(IReadOnlyList<object?> general, IReadOnlyList<object?> key)
        {
            if (general.Count != key.Count)
            {
                return false;
            }

            for (var index = 0; index < key.Count; index++)
            {
                var covered = general[index] is CkType type && key[index] is CkType at ? Substitution.Covers(type, at) : Equals(general[index], key[index]);
                if (!covered)
                {
                    return false;
                }
            }

            return true;
        }
    }

    /// <summary>Two keys are equal when each part is equal by its own equality, a type by its types' equality.</summary>
    private sealed class KeyEquality : IEqualityComparer<IReadOnlyList<object?>>
    {
        public static readonly KeyEquality Instance = new();

        public bool Equals(IReadOnlyList<object?>? x, IReadOnlyList<object?>? y) => x is not null && y is not null && x.SequenceEqual(y);

        public int GetHashCode(IReadOnlyList<object?> key) => key.Aggregate(key.Count, (hash, part) => HashCode.Combine(hash, part));
    }

    /// <summary>
    /// The impl methods of one name: those whose first parameter is a concrete type by that type, and the rest, a
    /// method of a generic impl or one without a first parameter, apart.
    /// </summary>
    private sealed class Answers
    {
        private readonly List<Answer> _all = [];
        private readonly List<Answer> _open = [];
        private readonly Dictionary<CkType, List<Answer>> _byFirst = [];

        public void Add(Answer answer)
        {
            _all.Add(answer);
            if (!answer.Generic && answer.Parameters is [{ } first, ..])
            {
                (_byFirst.TryGetValue(first, out var answers) ? answers : _byFirst[first] = []).Add(answer);
            }
            else
            {
                _open.Add(answer);
            }
        }

        /// <summary>The methods that may take <paramref name="takes"/>: a concrete one only at its first parameter's type.</summary>
        public IEnumerable<Answer> Taking(IReadOnlyList<CkType> takes) =>
            takes.Count == 0 ? _all : (_byFirst.GetValueOrDefault(takes[0]) ?? []).Concat(_open);
    }

    /// <summary>
    /// A method of an impl, with the type of each of its parameters, resolved once, null for a float leaf, and whether
    /// any holds a type parameter, so that it takes every instance it covers.
    /// </summary>
    private sealed record Answer(ImplDecl Impl, FnDecl Method, IReadOnlyList<CkType?> Parameters, bool Generic)
    {
        public static Answer Of(ImplDecl impl, FnDecl method, IReadOnlyList<CkType?> parameters) =>
            new(impl, method, parameters, parameters.Any(type => type is not null && Substitution.Reached(type) is not null));

        /// <summary>Whether the leading parameters take <paramref name="takes"/>, a method of a generic impl at any instance it covers.</summary>
        public bool Takes(IReadOnlyList<CkType> takes)
        {
            if (Parameters.Count < takes.Count)
            {
                return false;
            }

            for (var index = 0; index < takes.Count; index++)
            {
                if (Parameters[index] is not { } declared || !(Generic ? Substitution.Covers(declared, takes[index]) : declared == takes[index]))
                {
                    return false;
                }
            }

            return true;
        }
    }
}
