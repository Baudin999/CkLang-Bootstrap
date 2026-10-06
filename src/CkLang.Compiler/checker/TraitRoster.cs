using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The traits, impls, operators and Floor leaves the stdlib declares. It checks on load that every operator names a
/// trait that declares its method, and that String and List compose only declared traits.
/// </summary>
public sealed class TraitRoster
{
    private readonly Dictionary<string, TraitDecl> _traits = new(StringComparer.Ordinal);
    private readonly Dictionary<string, OperatorDecl> _infix = new(StringComparer.Ordinal);
    private readonly HashSet<string> _leaves = new(StringComparer.Ordinal);
    private readonly List<ImplDecl> _impls = [];

    private TraitRoster(IReadOnlyList<StdlibUnit> units)
    {
        foreach (var trait in units.SelectMany(unit => unit.All<TraitDecl>()))
        {
            _traits[trait.Name.Text] = trait;
        }

        foreach (var declaration in units.SelectMany(unit => unit.All<OperatorDecl>()).Where(declaration => declaration.Infix))
        {
            _infix[declaration.Glyph] = declaration;
        }

        foreach (var leaf in units.Where(unit => unit.Module.Text == Syntax.FloorModule).SelectMany(unit => unit.All<FnHead>()))
        {
            _leaves.Add(leaf.Name.Text);
        }

        _impls.AddRange(units.SelectMany(unit => unit.All<ImplDecl>()));
    }

    public IReadOnlyList<ImplDecl> Impls => _impls;

    public static TraitRoster Of(IReadOnlyList<StdlibUnit> units, Scalars scalars)
    {
        var roster = new TraitRoster(units);
        foreach (var declaration in roster._infix.Values)
        {
            roster.RequireMethod(declaration);
        }

        foreach (var name in new[] { StringType.StringName, ListType.ListName })
        {
            roster.RequireComposed(scalars.Newtype(name));
        }

        return roster;
    }

    public OperatorDecl Infix(string glyph) =>
        _infix.GetValueOrDefault(glyph) ?? throw new InvalidOperationException($"the parser let through the undeclared operator `{glyph}`");

    public bool IsLeaf(string name) => _leaves.Contains(name);

    private void RequireMethod(OperatorDecl declaration)
    {
        if (declaration.Trait is not { } trait || declaration.Method is not { } method)
        {
            return;
        }

        var declared = _traits.GetValueOrDefault(trait.Text) ?? throw new DiagnosticException(declaration.File, trait.Span,
            $"the operator `{declaration.Glyph}` names the trait `{trait.Text}`, which no stdlib unit declares",
            "Declare the trait in Prelude.ck, or name a declared one.");
        if (!declared.Methods.Any(name => name.Text == method.Text))
        {
            throw new DiagnosticException(declaration.File, method.Span,
                $"the trait `{trait.Text}` declares no method `{method.Text}`", "Call a method the trait declares.");
        }
    }

    private void RequireComposed(NewtypeDecl? newtype)
    {
        foreach (var trait in newtype?.Composes.Where(trait => !_traits.ContainsKey(trait.Text)) ?? [])
        {
            throw new DiagnosticException(newtype!.File, trait.Span, ErrorCodes.UnknownComposedTrait,
                $"`{newtype.Name.Text}` composes `{trait.Text}`, which no stdlib unit declares", "Compose a declared trait.");
        }
    }
}
