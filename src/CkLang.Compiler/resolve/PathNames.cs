using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves a path, each of its names, the way the place it stands in reads it: a value or a pattern names a variant
/// through its data type, `Color::Red`; a record literal names a record, or a variant through its data type; a call
/// names a module's function or a variant through its module first, then a variant through its data type, then a
/// trait's method, which the trait declares, then a type's named arithmetic, as `i32::checked`, then an effect's
/// operation. A path in a stdlib unit names a stdlib module, and a project file a project module or effect. A path
/// reaches a module through its namespace, `Game::Net::Socket::foo`, and from a file in a folder through a neighbour's
/// short name too, `Socket::foo`, as <see cref="ModuleTable.First"/> finds it. A function, a constant or a type of a module that
/// another module names through its path is one a header of it declares. A name of a path after one that is refused
/// holds the same refusal. The types a path writes are set in an expression and named in a pattern, as
/// <see cref="TypePlace"/> says.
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
        var place = TypePlace.Setting;
        var member = path.Segments[^1];
        if (member.Arguments is null && Entered(path.Segments, 1, scope, place) is { } entered)
        {
            if (entered is not ModuleSymbol module)
            {
                return;
            }

            var constant = _modules.Constant(module.Name, member.Name.Text);
            if (constant is null)
            {
                var refused = state.Refusals.Refuse(member.Span, member.Name,
                    $"the module `{module.Name}` declares no constant `{member.Name.Text}`", "Read a constant the module declares.", ErrorCodes.NoConstant);
                Write(member, refused, scope, place);
                return;
            }

            Write(member, state.Reach(file, member.Span, member.Name, constant), scope, place);
            return;
        }

        Variant(path.Segments, path.Span, scope, place, _ => NoValue(path, scope));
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

    /// <summary>
    /// The modules and the namespaces <paramref name="path"/> goes through, one for each of its first names, as
    /// `Game`, `Game::Net` and `Game::Net::Socket` of `Game::Net::Socket::foo`, as <see cref="ModuleTable.Reach"/> walks
    /// them from this file: each name before the last, up to the first that writes type arguments, when no data type
    /// bears the first. Empty when its first name reaches none of these, and for a lone name.
    /// </summary>
    private IReadOnlyList<Symbol> Through(IReadOnlyList<HirPathSegment> path)
    {
        if (path.Count < 2 || NamesData(path[0]))
        {
            return [];
        }

        var names = new List<string>();
        foreach (var segment in path.Take(path.Count - 1))
        {
            if (segment.Arguments is not null)
            {
                break;
            }

            names.Add(segment.Name.Text);
        }

        if (names.Count == 0)
        {
            return [];
        }

        return _modules.Reach(file, names);
    }

    /// <summary>
    /// The module <paramref name="path"/> goes through when exactly its last <paramref name="left"/> names follow it,
    /// as `Todo` of `Todo::Task` for one or of `Box::Mark::On` for two, entered as <see cref="Enter"/> enters it: the
    /// module, or the refusal of a namespace there. Null when the names before those reach no module or namespace.
    /// </summary>
    private Symbol? Entered(IReadOnlyList<HirPathSegment> path, int left, Scope scope, TypePlace place)
    {
        var through = Through(path);
        if (through.Count == 0 || through.Count != path.Count - left)
        {
            return null;
        }

        return Enter(path, through, scope, place);
    }

    /// <summary>
    /// Writes each of <paramref name="through"/> into its name of <paramref name="path"/>, and answers the module the
    /// last one is; a namespace there is refused at the name after it, which names no module in it, and every later
    /// name holds that refusal.
    /// </summary>
    private Symbol Enter(IReadOnlyList<HirPathSegment> path, IReadOnlyList<Symbol> through, Scope scope, TypePlace place)
    {
        for (var index = 0; index < through.Count; index++)
        {
            Write(path[index], through[index], scope, place);
        }

        if (through[^1] is ModuleSymbol module)
        {
            return module;
        }

        var space = ModuleTable.Name(through[^1]);
        var next = path[through.Count];
        var refused = state.Refusals.Refuse(next.Span, next.Name, $"the namespace `{space}` holds no module `{next.Name.Text}`",
            "Name a module of the namespace: a file in its folder, or a folder in it with its own module.", ErrorCodes.UnknownModule);
        foreach (var segment in path.Skip(through.Count))
        {
            Write(segment, refused, scope, place);
        }

        return refused;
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

    /// <summary>The variant a pattern names through its data type, `Shape::Circle { r }`.</summary>
    public Symbol Pattern(IReadOnlyList<HirPathSegment> path, HirSpan pattern, Scope scope)
    {
        var place = TypePlace.Naming;
        if (Entered(path, 1, scope, place) is { } entered)
        {
            return ModuleCase(path[^1], entered, scope, place);
        }

        return Variant(path, pattern, scope, place, owner => Undeclared(owner));
    }

    /// <summary>
    /// The case <paramref name="member"/>, `Task` of `Todo::Task` or `Conn` of `Game::Net::Socket::Conn`, names in a
    /// pattern or after `is` through <paramref name="entered"/>, the module before it or its refusal: the type the
    /// module declares, open as a bare type is.
    /// </summary>
    private Symbol ModuleCase(HirPathSegment member, Symbol entered, Scope scope, TypePlace place)
    {
        if (entered is not ModuleSymbol module)
        {
            return entered;
        }

        var type = types.Of(module.Name, member.Name.Text, generic: member.Arguments is not null);
        if (type is null)
        {
            return Write(member, NoTypeIn(module, member), scope, place);
        }

        if (state.Reach(file, member.Span, member.Name, type) is UnresolvedSymbol refused)
        {
            return Write(member, refused, scope, place);
        }

        var open = new OpenCaseSymbol([type]);
        return Write(member, open, scope, place);
    }

    private UnresolvedSymbol NoTypeIn(ModuleSymbol module, HirPathSegment member) => state.Refusals.Refuse(member.Span, member.Name,
        $"the module `{module.Name}` declares no type `{member.Name.Text}`", "Name a type the module declares.", ErrorCodes.UnknownType);

    /// <summary>
    /// The record or the variant a literal builds: a record, which may write its type arguments, or a variant named bare,
    /// which stays open where a variant bears the name, or a variant through its data type.
    /// </summary>
    public Symbol Record(HirRecord record, Scope scope)
    {
        var place = TypePlace.Setting;
        if (Entered(record.Name, 1, scope, place) is { } entered)
        {
            var member = record.Name[^1];
            if (entered is not ModuleSymbol module)
            {
                return entered;
            }

            var declared = _modules.Types(module.Name, member.Name.Text).OfType<RecordSymbol>().FirstOrDefault();
            if (declared is null)
            {
                return Write(member, NoTypeIn(module, member), scope, place);
            }

            return Write(member, state.Reach(file, member.Span, member.Name, declared), scope, place);
        }

        if (record.Name is not [var bare])
        {
            return Variant(record.Name, record.Span, scope, place, Undeclared);
        }

        return Write(bare, Bare(bare), scope, place);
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
        var place = TypePlace.Setting;
        var segments = path.Segments;
        var through = Through(segments);
        if (segments is [var only])
        {
            Write(only, Named(only, scope), scope, place);
        }
        else if (through.Count > 0)
        {
            ModuleMember(path, through, call, scope, place);
        }
        else if (segments is [var data, _] && NamesData(data))
        {
            Variant(segments, call, scope, place, Undeclared);
        }
        else if (Declarations.Trait(segments[0].Name.Text) is { } trait)
        {
            Method(path, state.Reach(file, segments[0].Span, segments[0].Name, trait), scope, place);
        }
        else if (Arithmetic(segments, scope) is ({ } type, var spelling))
        {
            Write(segments[0], type, scope, place);
            Write(segments[1], new ArithmeticSymbol(spelling), scope, place);
        }
        else
        {
            Function(path, scope, place);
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
    private void Method(HirPath path, Symbol reached, Scope scope, TypePlace place)
    {
        var segments = path.Segments;
        Write(segments[0], reached, scope, place);
        if (reached is not TraitSymbol trait)
        {
            foreach (var segment in segments.Skip(1))
            {
                Write(segment, reached, scope, place);
            }

            return;
        }

        var member = Member(path, trait);
        foreach (var segment in segments.Skip(1))
        {
            Write(segment, member, scope, place);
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
        if (effect is not null || _modules.First(file, name) is not null)
        {
            return null;
        }

        if (types.Of(name, owner.Arguments is not null, scope) is not { } type)
        {
            return null;
        }

        return (state.Reach(file, owner.Span, owner.Name, type), spelling);
    }

    /// <summary>
    /// What a call's path through a module names, <paramref name="through"/> the modules and namespaces of its first
    /// names: the function the module declares, `Game::Net::Socket::foo`, the function that answers an operation of an
    /// effect it provides, `LinuxDisk::File::remove`, or a variant of a data type it declares, `Box::Mark::On`.
    /// </summary>
    private void ModuleMember(HirPath path, IReadOnlyList<Symbol> through, HirSpan call, Scope scope, TypePlace place)
    {
        var segments = path.Segments;
        if (Enter(segments, through, scope, place) is not ModuleSymbol module)
        {
            return;
        }

        var left = segments.Count - through.Count;
        if (left == 2 && Answering(module, segments[^2], segments[^1]) is { } answering)
        {
            Write(segments[^2], answering.Effect, scope, place);
            Write(segments[^1], answering.Function, scope, place);
            return;
        }

        if (left == 2)
        {
            ThroughModuleVariant(segments, module, through.Count, scope, place);
            return;
        }

        if (left == 1)
        {
            Write(segments[^1], ModuleFunction(module, segments[^1]), scope, place);
            return;
        }

        var refused = state.Refusals.Refuse(call, $"`{Text(path.Span)}` names no function",
            "A call's path is `Module::function`, `Namespace::Module::function` or `Effect::operation`.", ErrorCodes.NoFunction);
        foreach (var segment in segments.Skip(through.Count))
        {
            Write(segment, refused, scope, place);
        }
    }

    /// <summary>`Effect::operation`, an effect's operation; a path that starts at no effect and no module is refused.</summary>
    private void Function(HirPath path, Scope scope, TypePlace place)
    {
        var segments = path.Segments;
        var owner = segments[0];
        var effect = file.Side == HirSide.Project ? Declarations.Effect(owner.Name.Text) : null;
        var reached = effect is null ? null : state.Reach(file, owner.Span, owner.Name, effect);
        var named = reached ?? state.Refusals.Refuse(owner.Span, owner.Name,
            $"cannot find module or effect `{owner.Name.Text}`",
            "Name a module of this project, or an effect one of its modules declares.",
            ErrorCodes.UnknownModule);
        Write(owner, named, scope, place);
        if (segments is not [_, var member])
        {
            var refused = named is UnresolvedSymbol ? named : state.Refusals.Refuse(path.Span, $"`{Text(path.Span)}` names no function",
                "A call's path is `Module::function`, `Namespace::Module::function` or `Effect::operation`.", ErrorCodes.NoFunction);
            foreach (var segment in segments.Skip(1))
            {
                Write(segment, refused, scope, place);
            }

            return;
        }

        Write(member, Member(named, member), scope, place);
    }

    /// <summary>
    /// What <paramref name="member"/> names through <paramref name="named"/>, what the path's first name reached: the
    /// operation an effect declares; a refused first name holds its refusal.
    /// </summary>
    private Symbol Member(Symbol named, HirPathSegment member)
    {
        var text = member.Name.Text;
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

    /// <summary>
    /// The effect <paramref name="effect"/> names and the function <paramref name="member"/> names through
    /// <paramref name="module"/>, when the module declares a function that answers that effect's operation of that name,
    /// as `LinuxDisk::File::remove` names `fn File::remove` of `LinuxDisk`; null for any other path.
    /// </summary>
    private (Symbol Effect, Symbol Function)? Answering(ModuleSymbol module, HirPathSegment effect, HirPathSegment member)
    {
        if (effect.Arguments is not null)
        {
            return null;
        }

        if (Declarations.Effect(effect.Name.Text) is not { } declared)
        {
            return null;
        }

        if (_modules.Function(module.Name, Syntax.Path(effect.Name.Text, member.Name.Text)) is not { } function)
        {
            return null;
        }

        return (state.Reach(file, effect.Span, effect.Name, declared), state.Reach(file, member.Span, member.Name, function));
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
    private Symbol Variant(IReadOnlyList<HirPathSegment> path, HirSpan at, Scope scope, TypePlace place,
        Func<HirPathSegment, UnresolvedSymbol> undeclared)
    {
        if (Entered(path, 2, scope, place) is { } entered)
        {
            if (entered is not ModuleSymbol declaring)
            {
                return entered;
            }

            return ThroughModuleVariant(path, declaring, path.Count - 2, scope, place);
        }

        if (path is not [var owner, { Arguments: null } member])
        {
            var written = HirPathSegment.SpanOf(path);
            var refused = state.Refusals.Refuse(at, $"`{Text(written)}` names no variant", VariantHelp, ErrorCodes.UnknownType);
            foreach (var segment in path)
            {
                Write(segment, refused, scope, place);
            }

            return refused;
        }

        var named = Owner(owner, member, scope, undeclared);
        var data = Data(named, owner, member);
        Write(owner, Written(named, data), scope, place);
        return Write(member, Variant(data, owner.Span, member), scope, place);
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
    /// `Box::Mark::On` or `Game::Box::Mark::On`: the variant of the data type <paramref name="module"/>, which the first
    /// <paramref name="through"/> names of <paramref name="path"/> name, declares, the way `Mark::On` names it bare.
    /// </summary>
    private Symbol ThroughModuleVariant(IReadOnlyList<HirPathSegment> path, ModuleSymbol module, int through, Scope scope,
        TypePlace place)
    {
        var typed = path[through];
        var variantName = path[through + 1];
        var declared = _modules.Types(module.Name, typed.Name.Text);
        if (declared.Count == 0)
        {
            var refused = NoTypeIn(module, typed);
            Write(typed, refused, scope, place);
            return Write(variantName, refused, scope, place);
        }

        var named = state.Reach(file, typed.Span, typed.Name, Preferred(declared));
        var data = Data(named, typed, variantName);
        Write(typed, Written(named, data), scope, place);
        return Write(variantName, Variant(data, HirPathSegment.SpanOf(path.Take(through + 1).ToList()), variantName), scope, place);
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

    /// <summary>
    /// Writes <paramref name="symbol"/> into <paramref name="segment"/>, and resolves the types it carries at
    /// <paramref name="place"/>.
    /// </summary>
    private Symbol Write(HirPathSegment segment, Symbol symbol, Scope scope, TypePlace place)
    {
        state.Write(segment.Symbol, symbol);
        types.Arguments(segment.Name, segment.Arguments, symbol, scope, place);
        return symbol;
    }

    private static string Text(HirSpan span) => span.File.Slice(span.Span);
}
