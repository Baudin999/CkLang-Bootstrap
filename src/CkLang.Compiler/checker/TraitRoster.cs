using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The traits, impls, operators and Floor leaves the stdlib declares. It checks on load that every operator names a
/// trait that declares its method, and that String and List compose only declared traits.
/// </summary>
public sealed class TraitRoster
{
    private readonly Dictionary<string, TraitDecl> _traits = new(StringComparer.Ordinal);
    private readonly HashSet<string> _leaves = new(StringComparer.Ordinal);
    private readonly List<ImplDecl> _impls = [];

    private readonly OperatorTable _operators;

    private TraitRoster(IReadOnlyList<SourceFile> units, OperatorTable operators)
    {
        _operators = operators;
        foreach (var trait in units.SelectMany(unit => unit.Items.OfType<TraitDecl>()))
        {
            _traits[trait.Name.Text] = trait;
        }

        foreach (var leaf in units.Where(unit => unit.Module.Name.Text == Syntax.FloorModule).SelectMany(unit => unit.Items.OfType<FnDecl>()))
        {
            _leaves.Add(leaf.Name.Text);
        }

        _impls.AddRange(units.SelectMany(unit => unit.Items.OfType<ImplDecl>()));
    }

    public IReadOnlyList<ImplDecl> Impls => _impls;

    /// <summary>The roster of <paramref name="units"/>, whose infix operators <paramref name="operators"/> maps by glyph.</summary>
    public static TraitRoster Of(IReadOnlyList<SourceFile> units, Scalars scalars, OperatorTable operators)
    {
        var roster = new TraitRoster(units, operators);
        foreach (var declaration in operators.Infix)
        {
            roster.RequireMethod(declaration);
        }

        foreach (var name in new[] { ListType.StringName, ListType.ListName })
        {
            roster.RequireComposed(scalars.Newtype(name));
        }

        return roster;
    }

    public OperatorDecl Infix(string glyph) => _operators.Declaration(glyph);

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
            throw new DiagnosticException(newtype!.File, trait.Span, ErrorCodes.UnknownComposedTrait,
                $"`{newtype.Name.Text}` composes `{trait.Text}`, which no stdlib unit declares", "Compose a declared trait.");
        }
    }
}
