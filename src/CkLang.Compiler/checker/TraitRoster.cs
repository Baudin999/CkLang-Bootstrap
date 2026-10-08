using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The traits, impls and Floor leaves of the stdlib and the program, one roster for both. It checks on load that every
/// operator names a trait that declares its method, that String and List compose only declared traits, that each impl
/// matches its trait, and that no two impls hold one key: the trait at the same types, where an alias is the type it
/// names.
/// </summary>
public sealed class TraitRoster
{
    private const string Separator = ", ";

    private readonly Dictionary<string, TraitDecl> _traits = new(StringComparer.Ordinal);
    private readonly HashSet<string> _leaves = new(StringComparer.Ordinal);
    private readonly List<(ImplDecl Impl, IReadOnlyList<object?> Key)> _impls = [];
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
            _leaves.Add(leaf.Name.Text);
        }

        _program.UnionWith(program.SelectMany(unit => unit.Kinds.Impls));
        foreach (var impl in units.SelectMany(unit => unit.Kinds.Impls))
        {
            Add(impl);
        }
    }

    /// <summary>
    /// The roster of the <paramref name="stdlib"/> and <paramref name="program"/> units, whose infix operators
    /// <paramref name="operators"/> maps by glyph.
    /// </summary>
    public static TraitRoster Of(IReadOnlyList<SourceFile> stdlib, IReadOnlyList<SourceFile> program, StdlibTypes types,
        OperatorTable operators, TypeResolver resolver)
    {
        var roster = new TraitRoster(stdlib, program, resolver);
        foreach (var declaration in operators.Infix)
        {
            roster.RequireMethod(declaration);
        }

        foreach (var name in new[] { ListType.StringName, ListType.ListName })
        {
            roster.RequireComposed(types.Newtype(name));
        }

        return roster;
    }

    public bool IsLeaf(string name) => _leaves.Contains(name);

    public bool Declares(string trait) => _traits.ContainsKey(trait);

    /// <summary>Every trait, by its name.</summary>
    public IReadOnlyDictionary<string, TraitDecl> Traits => _traits;

    /// <summary>
    /// Each trait <paramref name="type"/> is: each trait of one type parameter whose one application at the type the
    /// coherence table holds, as `Area` for `impl Area&lt;Rect&gt;`.
    /// </summary>
    public IReadOnlyList<TraitDecl> Implemented(CkType type) =>
        [.. _impls.Where(held => held.Key is [var only] && Equals(only, type)).Select(held => _traits[held.Impl.Trait.Name.Text])];

    /// <summary>Whether <paramref name="trait"/> is the declaration this roster holds under its name.</summary>
    public bool Holds(TraitDecl trait) => _traits.GetValueOrDefault(trait.Name.Text) == trait;

    /// <summary>Whether a program unit declares <paramref name="impl"/>, so the checker read its methods' bodies.</summary>
    public bool InProgram(ImplDecl impl) => _program.Contains(impl);

    /// <summary>The impl of <paramref name="trait"/> at <paramref name="arguments"/>, or null.</summary>
    public ImplDecl? Impl(string trait, TypeArguments arguments) => Held(trait, Key(arguments));

    /// <summary>The impl of <paramref name="trait"/>, a trait of one type parameter, at <paramref name="at"/>, or null.</summary>
    public ImplDecl? Impl(string trait, CkType at) => Held(trait, [at]);

    private ImplDecl? Held(string trait, List<object?> key) =>
        _impls.FirstOrDefault(held => held.Impl.Trait.Name.Text == trait && held.Key.SequenceEqual(key)).Impl;

    /// <summary>
    /// The one impl method named <paramref name="method"/>, of <paramref name="trait"/> or of any trait when it is
    /// null, whose leading parameters take <paramref name="takes"/>, or null when none does. Several are ambiguous,
    /// refused at <paramref name="at"/>.
    /// </summary>
    public (ImplDecl Impl, FnDecl Method)? Method(string? trait, string method, IReadOnlyList<CkType> takes, SourceText file, Token at)
    {
        List<(ImplDecl Impl, FnDecl Method)> found =
        [
            .. _impls.Where(held => trait is null || held.Impl.Trait.Name.Text == trait)
                .SelectMany(held => held.Impl.Methods
                    .Where(candidate => candidate.Name.Text == method && Takes(candidate.Signature, takes))
                    .Select(candidate => (held.Impl, candidate))),
        ];
        if (found.Count <= 1)
        {
            return found.Count == 0 ? null : found[0];
        }

        var impls = found.Select(candidate => candidate.Impl.File.Slice(candidate.Impl.Trait.Span)).Order(StringComparer.Ordinal).ToList();
        throw new DiagnosticException(file, at.Span,
            $"method `{method}` is ambiguous: declared by {string.Join(Separator, impls)}",
            $"Name the impl by its type to choose, as in `{impls[0]}::{method}(…)`.", code: ErrorCodes.AmbiguousMethod);
    }

    private bool Takes(FnSignature method, IReadOnlyList<CkType> takes) =>
        method.Parameters.Parameters.Count >= takes.Count
        && takes.Select((type, index) => Equals(ResolveIfLoaded(method.Parameters.Parameters[index].Type), type)).All(holds => holds);

    private CkType? ResolveIfLoaded(TypeRef? type) => type is null ? null : _resolver.ResolveIfLoaded(type);

    /// <summary>What a key compares: each type resolved, a float leaf by its name, and a size by its digits.</summary>
    private List<object?> Key(TypeArguments? arguments) =>
        [.. arguments?.Arguments.Select(argument => argument.Type is { } type ? (object?)ResolveIfLoaded(type) ?? type.Name.Text : argument.Size?.Text) ?? []];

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
        ImplSignatures.Require(impl, trait, _resolver);
        var key = Key(impl.Trait.Arguments);
        if (Held(name, key) is not null)
        {
            throw new DiagnosticException(impl.File, impl.Trait.Span,
                $"`{impl.File.Slice(impl.Trait.Span)}` is already implemented; one impl answers each trait at each type",
                "Remove this impl, or implement the trait at another type.", code: ErrorCodes.DuplicateImpl);
        }

        _impls.Add((impl, key));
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
}
