using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves a path, each of its names, the way the place it stands in reads it: a value or a pattern names a variant
/// through its data type, `Color::Red`; a record literal names a record, or a variant through its data type; a call
/// names a variant through its data type first, then a trait's method, which the trait declares, then a type's named
/// arithmetic, as `i32::checked`, then an effect's operation or a module's function. A path in a stdlib unit names a
/// stdlib module, and a project file a project module or effect. A function, a constant or a type of a module that
/// another module names through its path is one a header of it declares. A name of a path after one that is refused
/// holds the same refusal.
/// </summary>
public sealed class PathNames(ResolverState state, TypeNames types, HirFile file)
{
    /// <summary>The modules the paths of the file name, those of its side.</summary>
    private readonly ModuleTable _modules = state.Declarations.Modules(file.Side);

    private const string VariantHelp = "A variant is named by its data type and its own name, as in `Color::Red`.";

    private Declarations Declarations => state.Declarations;

    /// <summary>
    /// `Physics::mu` read as a value is the constant its module declares; `Color::Red` is the variant its data type
    /// declares; a path through no type is not delivered as a value.
    /// </summary>
    public void Value(HirPath path, Scope scope)
    {
        if (path.Segments is [{ Arguments: null } owner, { Arguments: null } member] && ModuleOf(owner) is { } module)
        {
            Write(owner, module, scope);
            var constant = _modules.Constant(module.Name, member.Name.Text);
            if (constant is null)
            {
                var refused = state.Refusals.Refuse(member.Span, member.Name,
                    $"the module `{module.Name}` declares no constant `{member.Name.Text}`", "Read a constant the module declares.", ErrorCodes.NoConstant);
                Write(member, refused, scope);
                return;
            }

            Write(member, Reach(module, member, constant), scope);
            return;
        }

        Variant(path.Segments, path.Span, scope, owner => state.Refusals.Refuse(path.Span,
            $"`{Text(path.Span)}` is a path, which is not delivered in programs yet",
            "This compiler checks a path in a stdlib unit's operator and impl bodies alone so far."));
    }

    /// <summary>The module <paramref name="owner"/> names as the first name of a value's path, when no data type bears that name.</summary>
    private ModuleSymbol? ModuleOf(HirPathSegment owner)
    {
        if (NamesData(owner))
        {
            return null;
        }

        return _modules.Module(owner.Name.Text);
    }

    /// <summary>Whether <paramref name="owner"/>, the first name of a path, names a data type with variants.</summary>
    private bool NamesData(HirPathSegment owner) => Declarations.Types(owner.Name.Text).OfType<DataSymbol>().Any();

    /// <summary>
    /// Whether <paramref name="path"/> names a data type's variant, `Color::Red`, or `Box::Color::Red` through its module.
    /// </summary>
    private bool NamesVariant(IReadOnlyList<HirPathSegment> path) =>
        path is [var data, _] && NamesData(data) || path is [{ Arguments: null } through, _, _] && ModuleOf(through) is not null;

    /// <summary>The variant a pattern names through its data type, `Shape::Circle { r }`.</summary>
    public Symbol Pattern(IReadOnlyList<HirPathSegment> path, HirSpan pattern, Scope scope)
    {
        if (ThroughModule(path) is { } module)
        {
            return ModuleCase(path, module, scope);
        }

        return Variant(path, pattern, scope, owner => Undeclared(owner));
    }

    /// <summary>
    /// The module a path of two names, `Todo::Task`, goes through to a type: its first name is a module of this side
    /// and no data type; a data type of that name keeps its variants, as `Color::Red`. Null for any other path.
    /// </summary>
    private ModuleSymbol? ThroughModule(IReadOnlyList<HirPathSegment> path)
    {
        if (path is not [{ Arguments: null } owner, _])
        {
            return null;
        }

        return ModuleOf(owner);
    }

    /// <summary>The case `Todo::Task` names in a pattern or after `is`: the type the module declares, open as a bare type is.</summary>
    private Symbol ModuleCase(IReadOnlyList<HirPathSegment> path, ModuleSymbol module, Scope scope)
    {
        Write(path[0], module, scope);
        var member = path[1];
        var type = types.Of(module.Name, member.Name.Text, generic: member.Arguments is not null);
        if (type is null)
        {
            return Write(member, NoTypeIn(module, member), scope);
        }

        if (Reach(module, member, type) is UnresolvedSymbol refused)
        {
            return Write(member, refused, scope);
        }

        var open = new OpenCaseSymbol([type]);
        return Write(member, open, scope);
    }

    private UnresolvedSymbol NoTypeIn(ModuleSymbol module, HirPathSegment member) => state.Refusals.Refuse(member.Span, member.Name,
        $"the module `{module.Name}` declares no type `{member.Name.Text}`", "Name a type the module declares.", ErrorCodes.UnknownType);

    /// <summary>
    /// The record or the variant a literal builds: a record, which may write its type arguments, or a variant named bare,
    /// which stays open where a variant bears the name, or a variant through its data type.
    /// </summary>
    public Symbol Record(HirRecord record, Scope scope)
    {
        if (ThroughModule(record.Name) is { } module)
        {
            var member = record.Name[1];
            Write(record.Name[0], module, scope);
            var declared = _modules.Types(module.Name, member.Name.Text).OfType<RecordSymbol>().FirstOrDefault();
            if (declared is null)
            {
                return Write(member, NoTypeIn(module, member), scope);
            }

            return Write(member, Reach(module, member, declared), scope);
        }

        if (record.Name is not [var bare])
        {
            return Variant(record.Name, record.Span, scope, Undeclared);
        }

        var named = Declarations.Types(bare.Name.Text).OfType<RecordSymbol>().FirstOrDefault();
        var variants = bare.Arguments is null ? Declarations.Variants(bare.Name.Text) : [];
        return Write(bare, variants.Count > 0 ? new OpenVariantSymbol(variants, named)
            : (Symbol?)named ?? state.Refusals.Refuse(bare.Span, bare.Name, $"no record named `{bare.Name.Text}` is declared",
                "Declare it with `record`, or check the name.", ErrorCodes.UnknownType), scope);
    }

    /// <summary>
    /// What a call's path names: a variant through its data type, a method a trait declares, whose impl the receiver's
    /// type chooses, or an effect's operation or a module's function.
    /// </summary>
    public void Callee(HirPath path, HirSpan call, Scope scope)
    {
        var segments = path.Segments;
        if (NamesVariant(segments))
        {
            Variant(segments, call, scope, Undeclared);
        }
        else if (Declarations.Trait(segments[0].Name.Text) is { } trait)
        {
            Method(path, trait, scope);
        }
        else if (Arithmetic(segments, scope) is ({ } type, var spelling))
        {
            Write(segments[0], type, scope);
            Write(segments[1], new ArithmeticSymbol(spelling), scope);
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
            ? trait.Methods.FirstOrDefault(method => method.Method.Name.Text == named.Name.Text) is { } declared
                ? declared
                : state.Refusals.Refuse(named.Span, named.Name, $"the trait `{trait.Trait.Head.Name.Text}` declares no method `{named.Name.Text}`",
                    "Call a method the trait declares.")
            : state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` names no method",
                "A trait method's path is `Trait<T>::method`, or `Trait::method` with the type taken from the first argument.");
        foreach (var segment in segments.Skip(1))
        {
            Write(segment, member, scope);
        }
    }

    /// <summary>
    /// The type a named arithmetic function's path, as `T::checked`, names first, and the function it names; null for a
    /// path of any other shape, or one whose first name an effect or a module bears, whose function of that name it
    /// calls.
    /// </summary>
    private (Symbol Type, ArithmeticSpelling Spelling)? Arithmetic(IReadOnlyList<HirPathSegment> segments, Scope scope)
    {
        if (segments is not [var owner, { Arguments: null } member] || ArithmeticSpellings.Named(member.Name.Text) is not { } spelling)
        {
            return null;
        }

        var name = owner.Name.Text;
        var effect = file.Side == HirSide.Project ? Declarations.Effect(name) : null;
        if (effect is not null || _modules.Module(name) is not null)
        {
            return null;
        }

        if (types.Of(name, owner.Arguments is not null, scope) is not { } type)
        {
            return null;
        }

        return (type, spelling);
    }

    /// <summary>`Effect::operation` or `Module::function`; an effect's name is looked up before a module's.</summary>
    private void Function(HirPath path, Scope scope)
    {
        var segments = path.Segments;
        var owner = segments[0];
        var effect = file.Side == HirSide.Project ? Declarations.Effect(owner.Name.Text) : null;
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
            ? effect.Operations.FirstOrDefault(operation => operation.Operation.Name.Text == text) is { } operation
                ? operation
                : state.Refusals.Refuse(member.Span, member.Name, $"the effect `{owner.Name.Text}` declares no operation `{text}`",
                    "Call an operation the effect declares.")
            : module is not null
                ? ModuleFunction(module, member)
                : named, scope);
    }

    /// <summary>The function <paramref name="member"/> names through <paramref name="module"/>, which must declare it and, for another module, publish it.</summary>
    private Symbol ModuleFunction(ModuleSymbol module, HirPathSegment member)
    {
        var text = member.Name.Text;
        if (_modules.Function(module.Name, text) is not { } function)
        {
            return state.Refusals.Refuse(member.Span, member.Name, $"the module `{module.Name}` declares no function `{text}`",
                "Call a function the module declares.");
        }

        return Reach(module, member, function);
    }

    /// <summary>
    /// `Data::Variant` or `Data&lt;T&gt;::Variant`, which names no variant in any other shape, refused at
    /// <paramref name="at"/>; an owner that names no type at all is refused by <paramref name="undeclared"/>.
    /// </summary>
    private Symbol Variant(IReadOnlyList<HirPathSegment> path, HirSpan at, Scope scope, Func<HirPathSegment, UnresolvedSymbol> undeclared)
    {
        if (path is [{ Arguments: null } through, var typed, { Arguments: null } variantName] && ModuleOf(through) is { } declaring)
        {
            return ThroughModuleVariant(path, declaring, typed, variantName, scope);
        }

        if (path is not [var owner, { Arguments: null } member])
        {
            var written = HirPathSegment.SpanOf(path);
            var refused = state.Refusals.Refuse(at, $"`{Text(written)}` names no variant", VariantHelp, ErrorCodes.UnknownType);
            foreach (var segment in path)
            {
                Write(segment, refused, scope);
            }

            return refused;
        }

        var data = Owner(owner, member, scope, undeclared);
        Write(owner, data, scope);
        return Write(member, data is DataSymbol union ? VariantOf(union, owner.Span, member) : data, scope);
    }

    /// <summary>
    /// The variant <paramref name="member"/> names of <paramref name="union"/>, which <paramref name="owner"/>, as
    /// written, names; a variant it lacks is refused.
    /// </summary>
    private Symbol VariantOf(DataSymbol union, HirSpan owner, HirPathSegment member) =>
        union.Variants.FirstOrDefault(variant => variant.Variant.Head.Name.Text == member.Name.Text) is { } variant
            ? variant
            : state.Refusals.Refuse(member.Span, member.Name, $"the data type `{Text(owner)}` has no variant `{member.Name.Text}`",
                "Name a variant the data type declares.", ErrorCodes.UnknownType);

    /// <summary>
    /// `Box::Mark::On`: the variant of the data type the module declares, the way `Mark::On` names it bare.
    /// </summary>
    private Symbol ThroughModuleVariant(IReadOnlyList<HirPathSegment> path, ModuleSymbol module, HirPathSegment typed,
        HirPathSegment variantName, Scope scope)
    {
        Write(path[0], module, scope);
        var data = _modules.Types(module.Name, typed.Name.Text).OfType<DataSymbol>().FirstOrDefault();
        if (data is null)
        {
            var refused = NoTypeIn(module, typed);
            Write(typed, refused, scope);
            return Write(variantName, refused, scope);
        }

        if (Reach(module, typed, data) is UnresolvedSymbol hidden)
        {
            Write(typed, hidden, scope);
            return Write(variantName, hidden, scope);
        }

        Write(typed, data, scope);
        return Write(variantName, VariantOf(data, HirPathSegment.SpanOf(path.Take(2).ToList()), variantName), scope);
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

    /// <summary><paramref name="item"/>, which <paramref name="member"/> names through <paramref name="module"/>, as this file reaches it.</summary>
    private Symbol Reach(ModuleSymbol module, HirPathSegment member, Symbol item) => state.Reach(file, module, member.Span, member.Name, item);

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="segment"/>, and resolves the types it carries.</summary>
    private Symbol Write(HirPathSegment segment, Symbol symbol, Scope scope)
    {
        state.Write(segment.Symbol, symbol);
        types.Arguments(segment.Arguments, scope);
        return symbol;
    }

    private static string Text(HirSpan span) => span.File.Slice(span.Span);
}
