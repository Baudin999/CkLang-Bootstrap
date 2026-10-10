using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves a path, each of its names, the way the place it stands in reads it: a value or a pattern names a variant
/// through its data type, `Color::Red`; a record literal names a record, or a variant through its data type; a call
/// names a variant through its data type first, then a trait's method, which the trait declares, then an effect's operation or a module's
/// function. A path in a stdlib unit names a stdlib module, and a project file a project module or effect. A name of a
/// path after one that is refused holds the same refusal.
/// </summary>
public sealed class PathNames(ResolverState state, TypeNames types, HirSide side)
{
    /// <summary>The modules the paths of a file of this side name.</summary>
    private readonly ModuleTable _modules = state.Declarations.Modules(side);

    private const string VariantHelp = "A variant is named by its data type and its own name, as in `Color::Red`.";

    private Declarations Declarations => state.Declarations;

    /// <summary>`Color::Red` read as a value; a path through no type is not delivered as a value.</summary>
    public void Value(HirPath path, Scope scope) => Variant(path.Segments, path.Span, scope, owner => state.Refusals.Refuse(path.Span,
        $"`{Text(path.Span)}` is a path, which is not delivered in programs yet",
        "This compiler checks a path in a stdlib unit's operator and impl bodies alone so far."));

    /// <summary>The variant a pattern names through its data type, `Shape::Circle { r }`.</summary>
    public Symbol Pattern(IReadOnlyList<HirPathSegment> path, HirSpan pattern, Scope scope) =>
        Variant(path, pattern, scope, owner => Undeclared(owner));

    /// <summary>
    /// The record or the variant a literal builds: a record or a variant named bare, which stays open where a variant
    /// bears the name, or a variant through its data type.
    /// </summary>
    public Symbol Record(HirRecord record, Scope scope)
    {
        if (record.Name is not [{ Arguments: null } bare])
        {
            return Variant(record.Name, record.Span, scope, Undeclared);
        }

        var named = Declarations.Types(bare.Name.Text).OfType<RecordSymbol>().FirstOrDefault();
        var variants = Declarations.Variants(bare.Name.Text);
        return state.Write(bare.Symbol, variants.Count > 0 ? new OpenVariantSymbol(variants, named)
            : (Symbol?)named ?? state.Refusals.Refuse(bare.Span, bare.Name, $"no record named `{bare.Name.Text}` is declared",
                "Declare it with `record`, or check the name.", ErrorCodes.UnknownType));
    }

    /// <summary>
    /// What a call's path names: a variant through its data type, a method a trait declares, whose impl the receiver's
    /// type chooses, or an effect's operation or a module's function.
    /// </summary>
    public void Callee(HirPath path, HirSpan call, Scope scope)
    {
        var segments = path.Segments;
        if (segments is [var data, _] && Declarations.Types(data.Name.Text).OfType<DataSymbol>().Any())
        {
            Variant(segments, call, scope, Undeclared);
        }
        else if (Declarations.Trait(segments[0].Name.Text) is { } trait)
        {
            Method(path, trait, scope);
        }
        else
        {
            Function(path, scope);
        }
    }

    /// <summary>
    /// `Trait::method` or `Trait&lt;T&gt;::method`: the trait, and the method it declares of that name. Only the impl that
    /// answers the call depends on types; the method is settled here. A method the trait does not declare is refused.
    /// </summary>
    private void Method(HirPath path, TraitSymbol trait, Scope scope)
    {
        var segments = path.Segments;
        Write(segments[0], trait, scope);
        Symbol member = segments is [_, { Arguments: null } named]
            ? trait.Trait.Methods.FirstOrDefault(method => method.Name.Text == named.Name.Text) is { } declared
                ? new TraitMethodSymbol(trait.Trait, declared)
                : state.Refusals.Refuse(named.Span, named.Name, $"the trait `{trait.Trait.Head.Name.Text}` declares no method `{named.Name.Text}`",
                    "Call a method the trait declares.")
            : state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` names no method",
                "A trait method's path is `Trait<T>::method`, or `Trait::method` with the type taken from the first argument.");
        foreach (var segment in segments.Skip(1))
        {
            Write(segment, member, scope);
        }
    }

    /// <summary>`Effect::operation` or `Module::function`; an effect's name is looked up before a module's.</summary>
    private void Function(HirPath path, Scope scope)
    {
        var segments = path.Segments;
        var owner = segments[0];
        var effect = side == HirSide.Project ? Declarations.Effect(owner.Name.Text) : null;
        var module = _modules.Module(owner.Name.Text);
        Symbol named = (Symbol?)effect ?? (Symbol?)module ?? state.Refusals.Refuse(owner.Span, owner.Name,
            $"cannot find module or effect `{owner.Name.Text}`",
            "Name a module of this project, or an effect one of its modules declares. A folder is not a namespace.");
        Write(owner, named, scope);
        if (segments is not [_, var member])
        {
            var refused = named is UnresolvedSymbol ? named : state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` names no function",
                "A call's path is `Module::function` or `Effect::operation`.");
            foreach (var segment in segments.Skip(1))
            {
                Write(segment, refused, scope);
            }

            return;
        }

        var text = member.Name.Text;
        Write(member, effect is not null
            ? effect.Effect.Operations.FirstOrDefault(operation => operation.Name.Text == text) is { } operation
                ? new OperationSymbol(effect.Effect, operation)
                : state.Refusals.Refuse(member.Span, member.Name, $"the effect `{owner.Name.Text}` declares no operation `{text}`",
                    "Call an operation the effect declares.")
            : module is not null
                ? (Symbol?)_modules.Function(module.Name, text) ?? state.Refusals.Refuse(member.Span, member.Name,
                    $"the module `{module.Name}` declares no function `{text}`", "Call a function the module declares.")
                : named, scope);
    }

    /// <summary>
    /// `Data::Variant` or `Data&lt;T&gt;::Variant`, which names no variant in any other shape, refused at
    /// <paramref name="at"/>; an owner that names no type at all is refused by <paramref name="undeclared"/>.
    /// </summary>
    private Symbol Variant(IReadOnlyList<HirPathSegment> path, HirSpan at, Scope scope, Func<HirPathSegment, UnresolvedSymbol> undeclared)
    {
        if (path is not [var owner, { Arguments: null } member])
        {
            var refused = state.Refusals.Refuse(at, $"`{Text(new HirSpan(at.File, new TextSpan(path[0].Span.Span.Start, path[^1].Span.Span.End), false))}` names no variant",
                VariantHelp, ErrorCodes.UnknownType);
            foreach (var segment in path)
            {
                Write(segment, refused, scope);
            }

            return refused;
        }

        var data = Owner(owner, member, scope, undeclared);
        Write(owner, data, scope);
        return Write(member, data is DataSymbol union
            ? union.Data.Variants.FirstOrDefault(variant => variant.Head.Name.Text == member.Name.Text) is { } variant
                ? Declarations.Of<VariantSymbol>(variant)
                : state.Refusals.Refuse(member.Span, member.Name, $"the data type `{union.Data.Head.Name.Text}` has no variant `{member.Name.Text}`",
                    "Name a variant the data type declares.", ErrorCodes.UnknownType)
            : data, scope);
    }

    /// <summary>
    /// The data type a variant's path names first: by its name and type arguments, `Option&lt;Int&gt;`, or by its name
    /// alone. A type that is no data type has no variant.
    /// </summary>
    private Symbol Owner(HirPathSegment owner, HirPathSegment member, Scope scope, Func<HirPathSegment, UnresolvedSymbol> undeclared)
    {
        var name = owner.Name.Text;
        if (owner.Arguments is not null)
        {
            return types.Of(name, generic: true, scope) switch
            {
                DataSymbol data => data,
                null => state.Refusals.Refuse(owner.Span, $"the type `{Text(owner.Span)}` is not known here",
                    "Name a data type the program or the stdlib declares.", ErrorCodes.UnknownType),
                { } other => state.Refusals.Refuse(owner.Span, $"`{Text(owner.Span)}` is not a data type, so it has no variant `{member.Name.Text}`",
                    "Only a data type has variants; reach one through its data type, as in `Option<Int>::None`.", ErrorCodes.NotData),
            };
        }

        var named = Declarations.Types(name);
        return (Symbol?)named.OfType<DataSymbol>().FirstOrDefault() ?? (named.Count > 0
            ? state.Refusals.Refuse(owner.Span, owner.Name, $"`{name}` is not a data type, so it has no variant `{member.Name.Text}`",
                "Only a data type has variants; reach one through its data type, as in `Color::Red`.", ErrorCodes.NotData)
            : undeclared(owner));
    }

    private UnresolvedSymbol Undeclared(HirPathSegment owner) => state.Refusals.Refuse(owner.Span, owner.Name,
        $"no data type named `{owner.Name.Text}` is declared", "Declare it with `data`, or check the name.", ErrorCodes.UnknownType);

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="segment"/>, and resolves the types it carries.</summary>
    private Symbol Write(HirPathSegment segment, Symbol symbol, Scope scope)
    {
        state.Write(segment.Symbol, symbol);
        types.Arguments(segment.Arguments, scope);
        return symbol;
    }

    private static string Text(HirSpan span) => span.File.Slice(span.Span);
}
