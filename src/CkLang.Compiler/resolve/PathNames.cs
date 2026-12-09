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
    /// declares; a path through no type is not delivered as a value, and one whose last name is a type was meant as a
    /// coercion, as in `x::u8`.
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

            Write(member, state.Reach(file, member.Span, member.Name, constant), scope);
            return;
        }

        Variant(path.Segments, path.Span, scope, _ => NoValue(path, scope));
    }

    /// <summary>
    /// The refusal of <paramref name="path"/>, a value's path through no data type and no module: one whose last name is
    /// a type was meant as a coercion, and any other is not delivered.
    /// </summary>
    private UnresolvedSymbol NoValue(HirPath path, Scope scope)
    {
        var last = path.Segments[^1];
        if (last.Arguments is not null || types.Of(last.Name.Text, generic: false, scope) is null)
        {
            return state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` is a path, which is not delivered in programs yet",
                "This compiler checks a path in a stdlib unit's operator and impl bodies alone so far.", ErrorCodes.NotDelivered);
        }

        var converted = HirPathSegment.SpanOf(path.Segments.SkipLast(1).ToList());
        return state.Refusals.Refuse(path.Span,
            $"`{Text(path.Span)}` is a path, and `{last.Name.Text}` is a type; a coercion is `{Text(converted)}::<{last.Name.Text}>`",
            "`a::b` is always a path, and `::<T>` always a coercion.", ErrorCodes.PathCoercion);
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

    /// <summary>Whether <paramref name="owner"/>, the first name of a path, names a data type with variants, or an alias of one.</summary>
    private bool NamesData(HirPathSegment owner)
    {
        foreach (var type in Declarations.Types(owner.Name.Text))
        {
            if (types.Data(type) is DataSymbol)
            {
                return true;
            }
        }

        return false;
    }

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

        if (state.Reach(file, member.Span, member.Name, type) is UnresolvedSymbol refused)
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

            return Write(member, state.Reach(file, member.Span, member.Name, declared), scope);
        }

        if (record.Name is not [var bare])
        {
            return Variant(record.Name, record.Span, scope, Undeclared);
        }

        return Write(bare, Bare(bare), scope);
    }

    /// <summary>
    /// What a literal names by one name, <paramref name="bare"/>: the variants of its name this file reaches, open, with
    /// the record of its name it reaches; else that record; refused when it reaches neither, as private when a record or
    /// a variant of another module bears the name.
    /// </summary>
    private Symbol Bare(HirPathSegment bare)
    {
        var written = new List<Symbol>();
        if (Declarations.Types(bare.Name.Text).OfType<RecordSymbol>().FirstOrDefault() is { } declared)
        {
            written.Add(declared);
        }

        if (bare.Arguments is null)
        {
            written.AddRange(Declarations.Variants(bare.Name.Text));
        }

        var reached = state.Reachable(file, written);
        var named = reached.OfType<RecordSymbol>().FirstOrDefault();
        var variants = reached.OfType<VariantSymbol>().ToList();
        if (variants.Count > 0)
        {
            return new OpenVariantSymbol(variants, named);
        }

        if (named is not null)
        {
            return named;
        }

        if (written.Count > 0)
        {
            return state.Reach(file, bare.Span, bare.Name, written[0]);
        }

        return state.Refusals.Refuse(bare.Span, bare.Name, $"no record named `{bare.Name.Text}` is declared",
            "Declare it with `record`, or check the name.", ErrorCodes.UnknownType);
    }

    /// <summary>
    /// What a call's path names: a function by its name alone with its types written after it, a variant through its
    /// data type, a method a trait declares, whose impl the receiver's type chooses, or an effect's operation or a
    /// module's function.
    /// </summary>
    public void Callee(HirPath path, HirSpan call, Scope scope)
    {
        var segments = path.Segments;
        if (segments is [var only])
        {
            Write(only, Named(only, scope), scope);
        }
        else if (NamesVariant(segments))
        {
            Variant(segments, call, scope, Undeclared);
        }
        else if (Declarations.Trait(segments[0].Name.Text) is { } trait)
        {
            Method(path, state.Reach(file, segments[0].Span, segments[0].Name, trait), scope);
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
    /// What the name of a call that writes its types after it, `make&lt;Int&gt;(42)`, names: what the scope binds it to,
    /// as this file reaches it; refused when the scope binds nothing.
    /// </summary>
    private Symbol Named(HirPathSegment only, Scope scope)
    {
        if (scope.Value(only.Name.Text) is not { } scoped)
        {
            return state.Refusals.Refuse(only.Span, only.Name, $"`{only.Name.Text}` is not bound here", "Declare the function it calls.", ErrorCodes.UnboundName);
        }

        return state.Reach(file, only.Span, only.Name, scoped);
    }

    /// <summary>
    /// `Trait::method` or `Trait&lt;T&gt;::method`, either with the method's own types after its name, as
    /// `Cut::cut&lt;2&gt;`: the trait, and the method it declares of that name. Only the impl that
    /// answers the call depends on types; the method is settled here. A method the trait does not declare is refused.
    /// </summary>
    private void Method(HirPath path, Symbol reached, Scope scope)
    {
        var segments = path.Segments;
        Write(segments[0], reached, scope);
        if (reached is not TraitSymbol trait)
        {
            foreach (var segment in segments.Skip(1))
            {
                Write(segment, reached, scope);
            }

            return;
        }

        var member = Member(path, trait);
        foreach (var segment in segments.Skip(1))
        {
            Write(segment, member, scope);
        }
    }

    /// <summary>The method of <paramref name="trait"/> that <paramref name="path"/>, `Trait::method`, names last.</summary>
    private Symbol Member(HirPath path, TraitSymbol trait)
    {
        if (path.Segments is not [_, var named])
        {
            return state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` names no method",
                "A trait method's path is `Trait<T>::method`, or `Trait::method` with the type taken from the first argument, and either may name the method's own types, as `Cut::cut<2>(xs)`.", ErrorCodes.NoMethod);
        }

        var declared = trait.Methods.FirstOrDefault(method => method.Method.Name.Text == named.Name.Text);
        if (declared is not null)
        {
            return declared;
        }

        return state.Refusals.Method(named.Span, named.Name, trait);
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

        return (state.Reach(file, owner.Span, owner.Name, type), spelling);
    }

    /// <summary>`Effect::operation` or `Module::function`; an effect's name is looked up before a module's.</summary>
    private void Function(HirPath path, Scope scope)
    {
        var segments = path.Segments;
        var owner = segments[0];
        var effect = file.Side == HirSide.Project ? Declarations.Effect(owner.Name.Text) : null;
        var module = _modules.Module(owner.Name.Text);
        var reached = effect is null ? null : state.Reach(file, owner.Span, owner.Name, effect);
        Symbol named = reached ?? (Symbol?)module ?? state.Refusals.Refuse(owner.Span, owner.Name,
            $"cannot find module or effect `{owner.Name.Text}`",
            "Name a module of this project, or an effect one of its modules declares. A folder is not a namespace.",
            ErrorCodes.UnknownModule);
        Write(owner, named, scope);
        if (segments is not [_, var member])
        {
            var refused = named is UnresolvedSymbol ? named : state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` names no function",
                "A call's path is `Module::function` or `Effect::operation`.", ErrorCodes.NoFunction);
            foreach (var segment in segments.Skip(1))
            {
                Write(segment, refused, scope);
            }

            return;
        }

        Write(member, Member(named, member), scope);
    }

    /// <summary>
    /// What <paramref name="member"/> names through <paramref name="named"/>, what the path's first name reached: the
    /// operation an effect declares, or the function a module declares; a refused first name holds its refusal.
    /// </summary>
    private Symbol Member(Symbol named, HirPathSegment member)
    {
        var text = member.Name.Text;
        if (named is ModuleSymbol module)
        {
            return ModuleFunction(module, member);
        }

        if (named is not EffectSymbol effect)
        {
            return named;
        }

        if (effect.Operations.FirstOrDefault(operation => operation.Operation.Name.Text == text) is { } operation)
        {
            return operation;
        }

        return state.Refusals.Refuse(member.Span, member.Name, $"the effect `{effect.Effect.Name.Text}` declares no operation `{text}`",
            "Call an operation the effect declares.", ErrorCodes.NoOperation);
    }

    /// <summary>The function <paramref name="member"/> names through <paramref name="module"/>, which must declare it and, for another module, publish it.</summary>
    private Symbol ModuleFunction(ModuleSymbol module, HirPathSegment member)
    {
        var text = member.Name.Text;
        if (_modules.Function(module.Name, text) is not { } function)
        {
            return state.Refusals.Refuse(member.Span, member.Name, $"the module `{module.Name}` declares no function `{text}`",
                "Call a function the module declares.", ErrorCodes.NoFunction);
        }

        return state.Reach(file, member.Span, member.Name, function);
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

        var named = Owner(owner, member, scope, undeclared);
        var data = Data(named, owner, member);
        Write(owner, Written(named, data), scope);
        return Write(member, Variant(data, owner.Span, member), scope);
    }

    /// <summary>
    /// What the first name of a variant's path holds: <paramref name="named"/>, the type it names as written, a data type
    /// or an alias of one, whose type the checker reads, `Option&lt;Int&gt;` of `Opt`; else <paramref name="data"/>, the
    /// refusal of it.
    /// </summary>
    private static Symbol Written(Symbol named, Symbol data)
    {
        if (data is DataSymbol)
        {
            return named;
        }

        return data;
    }

    /// <summary>
    /// The variant <paramref name="member"/> names of <paramref name="data"/>, the data type <paramref name="owner"/>,
    /// as written, names, as <see cref="TypeNames.Variant"/> finds it; a refusal of the data type stays itself.
    /// </summary>
    private Symbol Variant(Symbol data, HirSpan owner, HirPathSegment member)
    {
        if (data is not DataSymbol union)
        {
            return data;
        }

        return types.Variant(union, Text(owner), member.Span, member.Name);
    }

    /// <summary>
    /// `Box::Mark::On`: the variant of the data type the module declares, the way `Mark::On` names it bare.
    /// </summary>
    private Symbol ThroughModuleVariant(IReadOnlyList<HirPathSegment> path, ModuleSymbol module, HirPathSegment typed,
        HirPathSegment variantName, Scope scope)
    {
        Write(path[0], module, scope);
        var declared = _modules.Types(module.Name, typed.Name.Text);
        if (declared.Count == 0)
        {
            var refused = NoTypeIn(module, typed);
            Write(typed, refused, scope);
            return Write(variantName, refused, scope);
        }

        var named = state.Reach(file, typed.Span, typed.Name, Preferred(declared));
        var data = Data(named, typed, variantName);
        Write(typed, Written(named, data), scope);
        return Write(variantName, Variant(data, HirPathSegment.SpanOf(path.Take(2).ToList()), variantName), scope);
    }

    /// <summary>
    /// The type a variant's path names first, as this file reaches it: by its name and type arguments,
    /// `Option&lt;Int&gt;`, or by its name alone, a data type or an alias of one.
    /// </summary>
    private Symbol Owner(HirPathSegment owner, HirPathSegment member, Scope scope, Func<HirPathSegment, UnresolvedSymbol> undeclared)
    {
        if (owner.Arguments is not null)
        {
            if (types.Of(owner.Name.Text, generic: true, scope) is not { } generic)
            {
                return state.Refusals.Refuse(owner.Span, $"the type `{Text(owner.Span)}` is not known here",
                    "Name a data type the program or the stdlib declares.", ErrorCodes.UnknownType);
            }

            return state.Reach(file, owner.Span, owner.Name, generic);
        }

        var named = Declarations.Types(owner.Name.Text);
        if (named.Count == 0)
        {
            return undeclared(owner);
        }

        return state.Reach(file, owner.Span, owner.Name, Preferred(named));
    }

    /// <summary>The data type among <paramref name="named"/>, the types of one name, else the first of them.</summary>
    private static Symbol Preferred(IReadOnlyList<Symbol> named) => named.OfType<DataSymbol>().FirstOrDefault() ?? named[0];

    /// <summary>
    /// The data type <paramref name="type"/>, which <paramref name="owner"/> names before <paramref name="member"/>, is,
    /// through an alias as <see cref="TypeNames.Data"/> follows it; refused when it is no data type, and a refusal
    /// stays itself.
    /// </summary>
    private Symbol Data(Symbol type, HirPathSegment owner, HirPathSegment member)
    {
        if (types.Data(type) is { } data)
        {
            return data;
        }

        return state.Refusals.Refuse(owner.Span, owner.Name, $"`{Text(owner.Span)}` is not a data type, so it has no variant `{member.Name.Text}`",
            "Only a data type has variants; reach one through its data type, as in `Color::Red` or `Option<Int>::None`.", ErrorCodes.NotData);
    }

    private UnresolvedSymbol Undeclared(HirPathSegment owner) => state.Refusals.Refuse(owner.Span, owner.Name,
        $"no data type named `{owner.Name.Text}` is declared", "Declare it with `data`, or check the name.", ErrorCodes.UnknownType);

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="segment"/>, and resolves the types it carries.</summary>
    private Symbol Write(HirPathSegment segment, Symbol symbol, Scope scope)
    {
        state.Write(segment.Symbol, symbol);
        types.Arguments(segment.Name, segment.Arguments, symbol, scope);
        return symbol;
    }

    private static string Text(HirSpan span) => span.File.Slice(span.Span);
}
