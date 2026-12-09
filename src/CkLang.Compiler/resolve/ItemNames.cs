using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves the names of every item of one file: the types and traits its declarations write, the type parameters
/// they declare, and through <see cref="BodyNames"/> every body. The functions and constants of the file's module are its outermost
/// scope, so a call may name one declared later or in another file of the module. A function's type parameters are in
/// scope in its signature and body, an impl's in each of its methods, a trait's in each method it declares.
/// </summary>
public sealed class ItemNames : IHirItemVisitor<bool>
{
    private const string EffectHelp = "Name an effect a module of this project declares.";

    private readonly ResolverState _state;
    private readonly TypeNames _types;
    private readonly BodyNames _bodies;
    private readonly Scope _file;

    /// <summary>The file whose items it resolves.</summary>
    private readonly HirFile _reader;

    private ItemNames(ResolverState state, HirFile file, Scope scope)
    {
        _state = state;
        _reader = file;
        _types = new TypeNames(state, file);
        _bodies = new BodyNames(state, _types, file);
        _file = scope;
    }

    /// <summary>
    /// The names of <paramref name="file"/>, to resolve: its scope, which binds its module's functions and constants,
    /// and how it reads the target of each alias it declares, noted in <paramref name="state"/>, so a path in any file
    /// may follow the alias before this file is resolved.
    /// </summary>
    public static ItemNames Open(ResolverState state, HirFile file)
    {
        var modules = state.Declarations.Modules(file.Side);
        var scope = Scope.Root(file.Side);
        foreach (var (name, function) in modules.Functions(file.Module.Name.Text))
        {
            scope.Bind(name, function);
        }

        foreach (var constant in modules.Constants(file.Module.Name.Text))
        {
            scope.Bind(constant.Const.Name.Text, constant);
        }

        var items = new ItemNames(state, file, scope);
        foreach (var item in file.Items)
        {
            if (item is HirAlias alias)
            {
                state.Declare(alias, () => items.Alias(alias));
            }

            if (item is HirImpl impl)
            {
                state.Declare(impl, () => items.Head(impl));
            }
        }

        return items;
    }

    /// <summary>Resolves every name of its file, whose paths name the modules of its own side.</summary>
    public void Resolve()
    {
        var module = _reader.Module;
        if (module.Effect is { } effect)
        {
            _state.Write(module.Provides, Effect(_state, _reader, module.Span, effect) ?? _state.Refusals.Refuse(module.Span, effect,
                $"`{module.Name.Text}` provides `{effect.Text}`, which is no effect", EffectHelp, ErrorCodes.UnknownEffect));
        }

        if (_state.Declarations.Mock(module.Name.Text) is { } mock)
        {
            _state.Write(module.Mock, mock);
        }

        foreach (var item in _reader.Items)
        {
            item.Accept(this);
        }
    }

    /// <summary>The effect <paramref name="name"/>, written in <paramref name="reader"/> at <paramref name="at"/>, names, as the reader reaches it, or null when no effect bears it.</summary>
    private static Symbol? Effect(ResolverState state, HirFile reader, HirSpan at, Token name)
    {
        if (state.Declarations.Effect(name.Text) is not { } effect)
        {
            return null;
        }

        return state.Reach(reader, at, name, effect);
    }

    public bool VisitFn(HirFn fn) => Function(fn, _file, taken: []);

    public bool VisitConst(HirConst constant)
    {
        var symbol = _state.Read(constant.Declares);
        _types.Value(constant.Type, _file);
        _bodies.Expression(constant.Value, _file, symbol);
        return true;
    }

    /// <summary>The config file's value, of the record its type names, which the config file declares.</summary>
    public bool VisitConfig(HirConfig config)
    {
        _types.Value(config.Type, _file);
        _bodies.Data(config.Value, _file);
        return true;
    }

    /// <summary>A record: its type parameters, and its fields' types, which read them.</summary>
    public bool VisitRecordDecl(HirRecordDecl record)
    {
        var scope = _file.Inner();
        Declare(record.Head.Generics, record.Name, scope);
        Fields(record, scope);
        return true;
    }

    /// <summary>
    /// A data type: its type parameters, and each variant, which lists the ones it uses, `Some&lt;T&gt;`, and reads
    /// only those in its fields.
    /// </summary>
    public bool VisitData(HirData data)
    {
        var scope = _file.Inner();
        Declare(data.Head.Generics, data.Head.Name, scope);
        foreach (var variant in data.Variants)
        {
            var listed = _file.Inner();
            foreach (var parameter in variant.Head.Generics?.Parameters ?? [])
            {
                var named = _state.Write(parameter.Symbol, (Symbol?)scope.Type(parameter.Name.Text) ?? _state.Refusals.Refuse(parameter.Span, parameter.Name,
                    $"`{data.Head.Name.Text}` declares no type parameter `{parameter.Name.Text}`",
                    "A variant uses the type parameters its data type declares, as in `data Option<T> { | Some<T> | None }`.", ErrorCodes.UnknownType));
                if (named is TypeParameterSymbol known)
                {
                    listed.Bind(known.Name.Text, known);
                }
            }

            Fields(variant, listed);
        }

        return true;
    }

    public bool VisitEffect(HirEffect effect)
    {
        foreach (var operation in effect.Operations)
        {
            Function(operation, _file, taken: []);
        }

        return true;
    }

    public bool VisitTrait(HirTrait trait)
    {
        var scope = _file.Inner();
        Declare(trait.Head.Generics, trait.Head.Name, scope);
        Guards(trait.Where, scope, trait.Head.Generics?.Parameters ?? [], trait.Head.Name.Text, taken: []);
        _state.Refusals.NoBounds(trait.Where);
        Fields(trait, scope);
        Composes(trait.Composes, trait.Head.Name, scope);
        foreach (var method in trait.Methods)
        {
            Function(method, scope, taken: []);
        }

        return true;
    }

    /// <summary>
    /// An impl, whose type parameters are in scope in each of its methods; the fields of the state it names, an
    /// actor's, are bound by their names in that scope too, so its methods read and write them bare. Each field of its
    /// trait it fixes names a field the trait declares, and its value reads the impl's type parameters.
    /// </summary>
    public bool VisitImpl(HirImpl impl)
    {
        var scope = _state.Head(impl);
        _types.Fixed(impl, scope);
        foreach (var method in impl.Methods)
        {
            Function(method, scope, taken: impl.Generics?.Parameters ?? []);
        }

        return true;
    }

    /// <summary>
    /// The head of <paramref name="impl"/>, read once, here or by a part that asks which traits a type implements: its
    /// type parameters, the trait it implements and its `where`, in the scope it answers, which its methods read.
    /// </summary>
    private Scope Head(HirImpl impl)
    {
        var scope = _file.Inner();
        foreach (var field in impl.State?.Fields ?? [])
        {
            _state.Bind(scope, field.Span, field.Name, _state.Read(field.Declares));
        }

        var generics = impl.Generics?.Parameters ?? [];
        Declare(impl.Generics, impl.Trait is HirNamedType named ? named.Name : null, scope);
        _types.Trait(impl.Trait, scope, trait => _state.Refusals.Refuse(trait.Span, trait.Name, $"`{trait.Name.Text}` is no trait",
            "Implement a trait the program or the stdlib declares.", ErrorCodes.ImplOfNoTrait));
        if (impl.Trait is not HirNamedType)
        {
            _state.Refusals.Refuse(impl.Trait.Span, $"`{impl.Written}` names no trait: an impl implements a trait at its types",
                "Implement a trait the program or the stdlib declares, as `impl Area<Square> { … }`.", ErrorCodes.ImplOfNoTrait);
        }

        Guards(impl.Where, scope, generics, owner: null, taken: []);
        _state.Refusals.NoBounds(impl.Where);
        return scope;
    }

    /// <summary>
    /// A mock, which only a module that provides an effect holds: each field of its state, its value, then bound by its
    /// name in the scope of the mock, so its functions read and write it bare; then each function. Its type is its
    /// record's field's, which the record resolves.
    /// </summary>
    public bool VisitMock(HirMock mock)
    {
        if (_reader.Module.Effect is null)
        {
            _state.Refusals.Refuse(mock.Span, $"`{_reader.Module.Name.Text}` holds a mock but provides no effect, so no operation reaches it",
                $"Declare the effect it stands in for, as in `mod {_reader.Module.Name.Text} provides Console`, or drop the mock.", ErrorCodes.MockWithoutEffect);
        }

        var scope = _file.Inner();
        foreach (var field in mock.State.Fields)
        {
            var symbol = _state.Read(field.Declares);
            _bodies.Expression(field.Value, scope, symbol);
            _state.Bind(scope, field.Span, field.Name, symbol);
        }

        foreach (var function in mock.Functions)
        {
            Function(function, scope, taken: []);
        }

        return true;
    }

    /// <summary>
    /// The state of a type, an actor's: each field's value, which reads only what its module reaches. Its type is its
    /// record's field's, which the record resolves.
    /// </summary>
    public bool VisitState(HirState state)
    {
        foreach (var field in state.Fields)
        {
            _bodies.Expression(field.Value, _file, _state.Read(field.Declares));
        }

        return true;
    }

    /// <summary>A leaf, whose attributes are literals and name nothing.</summary>
    public bool VisitLeaf(HirLeaf leaf) => true;

    /// <summary>An alias, whose target is read once, here or by a path that follows it first.</summary>
    public bool VisitAlias(HirAlias alias)
    {
        _state.Target(alias);
        return true;
    }

    /// <summary>The target of <paramref name="alias"/>, read in a scope that holds the parameters its head declares.</summary>
    private void Alias(HirAlias alias)
    {
        var scope = _file.Inner();
        Declare(alias.Head.Generics, alias.Name, scope);
        _types.Value(alias.Target, scope);
    }

    public bool VisitDistinct(HirDistinct distinct)
    {
        var scope = _file.Inner();
        Declare(distinct.Head.Generics, distinct.Name, scope);
        _types.Value(distinct.Representation, scope);
        return true;
    }

    public bool VisitNewtype(HirNewtype newtype)
    {
        var scope = _file.Inner();
        Declare(newtype.Head.Generics, newtype.Head.Name, scope);
        return true;
    }

    /// <summary>
    /// An operator: the application its `trait:` attribute writes declares each type parameter its signature reads, as
    /// `A` of `Add&lt;A, B, R&gt;`, and its body reads its parameters and `trait`, the impl of that trait. The witness is
    /// bound with those type parameters, outside the scope of the operator's parameters: it names the impl each
    /// application settles, never a value, so like a module's function no lambda captures it.
    /// </summary>
    public bool VisitOperator(HirOperatorDecl declaration)
    {
        var scope = _file.Inner();
        var function = _state.Read(declaration.Declares);
        var glyph = string.Concat(declaration.Glyph.Select(token => token.Text));
        var witness = declaration.Attributes.OfType<HirTypeAttribute>().FirstOrDefault(attribute => attribute.Name.Is(Syntax.Trait));
        foreach (var attribute in declaration.Attributes)
        {
            if (attribute == witness)
            {
                Implicit(witness.Type, scope);
                _types.Trait(witness.Type, scope, trait => _state.Refusals.Refuse(trait.Span, trait.Name,
                    $"the operator `{glyph}` names the trait `{trait.Name.Text}`, which no stdlib unit declares",
                    "Declare the trait in Prelude.ck, or name a declared one.", ErrorCodes.OperatorTraitUnknown));
            }
            else
            {
                Attribute(attribute, scope, function);
            }
        }

        var body = Signature(declaration.Signature, scope, own: [], taken: [], owner: glyph, function, bound: null);
        if (witness is not null)
        {
            var symbol = new WitnessSymbol(declaration, witness);
            _state.Write<Symbol?>(witness.Declares, symbol);
            scope.Bind(Syntax.Trait, symbol);
        }

        _bodies.Body(declaration.Body, body, function);
        return true;
    }

    /// <summary>
    /// A function, an operation or a method, inside <paramref name="outer"/>: its own type parameters are those its
    /// `where` may guard, and never the impl's it takes, <paramref name="taken"/>.
    /// </summary>
    private bool Function(HirFn fn, Scope outer, IReadOnlyList<HirTypeParameter> taken)
    {
        var scope = outer.Inner();
        var signature = fn.Signature;
        var function = _state.Read(fn.Declares);
        if (fn.Rec is { } rec)
        {
            _bodies.Expression(rec, outer, function);
        }

        Declare(signature.Generics, fn.Name, scope);
        var bound = new List<HirTypeParameter>();
        var body = Signature(signature, scope, signature.Generics?.Parameters ?? [], taken, fn.Name.Text, function, bound);
        if (bound.Count > 0)
        {
            _state.Write(fn.Bound, bound);
        }

        Row(signature.Row, fn.Name);
        if (fn.Body is { } block)
        {
            _bodies.Body(block, body, function);
        }

        return true;
    }

    /// <summary>
    /// A signature's `where`, parameters and result, inside <paramref name="scope"/>, which holds its type parameters;
    /// answers the scope of its body, which holds its parameters, each owned by <paramref name="function"/>. A second
    /// parameter of a name is refused: it declares
    /// its own symbol, which no name reaches. Its `where` guards the type parameters of <paramref name="own"/>, and none
    /// of its impl's, <paramref name="taken"/>. Where <paramref name="bound"/> is given, its parameters' types read what
    /// they are given, and bind a value parameter where they first name it, as <see cref="TypeNames.Pattern"/> says, and
    /// a parameter's type that names a trait stands for a type parameter of its own, guarded by the trait; each type
    /// parameter a trait guards holds each field of the trait as a value parameter of the function, as
    /// <see cref="Fielded"/> declares them. Each joins <paramref name="bound"/>. All of them are read before any parameter
    /// is bound, so a parameter never takes the name of a value parameter one binds.
    /// </summary>
    private Scope Signature(HirSignature signature, Scope scope, IReadOnlyList<HirTypeParameter> own, IReadOnlyList<HirTypeParameter> taken,
        string owner, OwnerSymbol function, List<HirTypeParameter>? bound)
    {
        Guards(signature.Where, scope, own, owner, taken);
        Bounds(signature.Where, scope);
        var guarded = new List<TypeParameterSymbol>();
        if (bound is not null)
        {
            guarded.AddRange(own.Select(_state.TypeParameter).OfType<TypeParameterSymbol>());
        }

        foreach (var symbol in guarded)
        {
            _state.Hold(symbol);
        }

        foreach (var parameter in signature.Parameters.Parameters)
        {
            if (bound is null)
            {
                _types.Value(parameter.Type, scope);
            }
            else
            {
                _types.Pattern(parameter.Type, scope, (named, part) => Bind(named, part, scope, bound), (named, trait) => Stand(named, trait, bound, guarded));
            }
        }

        foreach (var symbol in guarded)
        {
            Fielded(symbol, bound!);
        }

        var body = scope.Inner();
        _state.BindOnce(signature.Parameters.Parameters, body, parameter =>
        {
            _state.Write(parameter.Owner, function);
            return _state.Write(parameter.Symbol, new ParameterSymbol(parameter));
        }, parameter => _state.Refusals.Parameter(parameter, $"`{owner}`"));

        _types.Value(signature.Returns, scope);
        return body;
    }

    /// <summary>
    /// The value parameter <paramref name="named"/> declares where a parameter's type first names it, as `n` of
    /// `String&lt;size: n&gt;`, bound as <paramref name="part"/>, the parameter of the type it gives, whose type it is
    /// of, and bound in <paramref name="scope"/>, the scope of its function's type parameters, so each later type that
    /// names it reads it. It joins <paramref name="bound"/>, the value parameters its function binds.
    /// </summary>
    private Symbol Bind(HirNamedType named, HirTypeParameter part, Scope scope, List<HirTypeParameter> bound)
    {
        var parameter = new HirTypeParameter(named.Span, named.Name, type: null) { Binds = part };
        var symbol = _state.Write(parameter.Symbol, new TypeParameterSymbol(parameter, named.Name));
        _state.Bind(scope, named.Span, named.Name, symbol);
        bound.Add(parameter);
        return symbol;
    }

    /// <summary>The traits <paramref name="guard"/> names among its types, whose fields the type parameter it guards has as parts.</summary>
    private List<TraitSymbol> Traits(HirGuard guard)
    {
        IEnumerable<HirType> types = [guard.First, .. guard.Joined.Select(joined => joined.Type)];
        var traits = new List<TraitSymbol>();
        foreach (var type in types.OfType<HirNamedType>())
        {
            if (_state.Read(type.Symbol) is TraitSymbol trait)
            {
                traits.Add(trait);
            }
        }

        return traits;
    }

    /// <summary>
    /// The type parameter <paramref name="named"/>, a parameter's type that names a trait, as `Foo` of
    /// `fn getBar(f: Foo&lt;bar: b&gt;)`, stands for: the type of the value passed, which has the trait. It is a type
    /// parameter of its function no name reaches, and joins <paramref name="bound"/>.
    /// </summary>
    private TypeParameterSymbol Stand(HirNamedType named, TraitSymbol trait, List<HirTypeParameter> bound, List<TypeParameterSymbol> guarded)
    {
        var parameter = new HirTypeParameter(named.Span, named.Name, type: null) { Trait = named };
        var symbol = new TypeParameterSymbol(parameter, named.Name);
        _state.Write(parameter.Symbol, symbol);
        bound.Add(parameter);
        _state.Guard(symbol, [trait]);
        _state.Hold(symbol);
        guarded.Add(symbol);
        return symbol;
    }

    /// <summary>
    /// The value parameters <paramref name="guarded"/>, a type parameter of a function its traits guard, holds: one for
    /// each field of each of them, as `bar` of `Foo` for `C` of `where C is Foo`, declared where a parameter's type first
    /// binds it, as `b` of `C&lt;bar: b&gt;`, or here, in the order the traits declare them. Each joins
    /// <paramref name="bound"/>.
    /// </summary>
    private void Fielded(TypeParameterSymbol guarded, List<HirTypeParameter> bound)
    {
        foreach (var field in _state.Traits(guarded).SelectMany(trait => trait.Fields))
        {
            var held = _state.Field(guarded, field, guarded.Declaration.Span, field.Field.Name);
            bound.Add((HirTypeParameter)held.Declaration);
        }
    }

    /// <summary>
    /// The guards of a `where`: each names one of <paramref name="own"/>, the type parameters of
    /// <paramref name="owner"/>, and guards it once, and each type it lists is a type or a trait. A method's `where`
    /// guards none of <paramref name="taken"/>, the type parameters of its impl.
    /// </summary>
    private void Guards(HirWhere? where, Scope scope, IReadOnlyList<HirTypeParameter> own, string? owner, IReadOnlyList<HirTypeParameter> taken)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var guard in where?.Guards ?? [])
        {
            var name = guard.Name;
            var guarded = _state.Write(guard.Symbol, own.Any(parameter => parameter.Name.Text == name.Text) && scope.Type(name.Text) is { } parameter
                ? parameter
                : taken.Any(parameter => parameter.Name.Text == name.Text) ? _state.Refusals.Refuse(guard.Span, name,
                    $"`{name.Text}` is a type parameter of the impl, so the `where` of `{owner}` cannot guard it",
                    $"Guard a type parameter `{owner}` declares, or test `{name.Text}` on an arm, as in `| Some(t) where {name.Text} is Area => …`.",
                    ErrorCodes.UnknownType)
                : _state.Refusals.Refuse(guard.Span, name, owner is null
                    ? $"`{name.Text}` is no type parameter here, so it takes no guard"
                    : $"`{name.Text}` is no type parameter of `{owner}`, so it takes no guard",
                    $"Guard a type parameter it declares, as in `where T is i32 or i64`.", ErrorCodes.UnknownType));
            if (guarded is TypeParameterSymbol && !seen.Add(name.Text))
            {
                _state.Refusals.Refuse(guard.Span, name, $"{(owner is null ? "the impl" : $"`{owner}`")} guards `{name.Text}` twice",
                    $"Join every type `{name.Text}` may take in one guard with `or`.", ErrorCodes.GuardTwice);
            }
            _types.Guard(guard.First, scope);
            foreach (var joined in guard.Joined)
            {
                _types.Guard(joined.Type, scope);
            }

            if (guarded is TypeParameterSymbol guardedParameter)
            {
                _state.Guard(guardedParameter, Traits(guard));
            }
        }
    }

    /// <summary>
    /// The bounds of a function's `where`: each name in them is a value parameter of the function or of its impl, in
    /// <paramref name="scope"/>, which an instance holds a number for. Any other name, a type parameter among them, is
    /// refused: a bound compares numbers alone.
    /// </summary>
    private void Bounds(HirWhere? where, Scope scope)
    {
        foreach (var comparison in where?.Bounds ?? [])
        {
            if (!HirComparison.Written.Contains(comparison.Glyph))
            {
                _state.Refusals.Refuse(comparison.Span, $"`{comparison.Glyph}` is no comparison a bound writes",
                    $"Compare with one of {string.Join(", ", HirComparison.Written)}, as `q - p <= 18`.", ErrorCodes.BoundForm);
            }

            foreach (var named in comparison.Nodes.OfType<HirNamedType>())
            {
                var parameter = scope.Type(named.Name.Text);
                if (IsValue(parameter))
                {
                    _state.Write(named.Symbol, parameter!);
                    continue;
                }

                _state.Write(named.Symbol, _state.Refusals.Refuse(named.Span, named.Name,
                    $"`{named.Name.Text}` is no value parameter here, and a bound compares value parameters and numbers alone",
                    "Compare value parameters of the function or of its impl, as `where q >= p`.", ErrorCodes.BoundForm));
            }
        }
    }

    /// <summary>Whether <paramref name="parameter"/> is a value parameter: one a type is written for, or one a parameter's type binds.</summary>
    private static bool IsValue(TypeParameterSymbol? parameter)
    {
        if (parameter?.Declaration is not HirTypeParameter declared)
        {
            return false;
        }

        return declared.Type is not null || declared.Binds is not null;
    }

    /// <summary>Each effect a row names by its bare name, which the project declares; a path is refused.</summary>
    private void Row(HirEffectRow? row, Token name)
    {
        foreach (var entry in row?.Effects ?? [])
        {
            if (entry.Segments is [var bare])
            {
                _state.Write(bare.Symbol, Effect(_state, _reader, bare.Span, bare.Name) ?? _state.Refusals.Refuse(bare.Span, bare.Name,
                    $"`{name.Text}` names `{bare.Name.Text}` in its row, which is no effect", EffectHelp, ErrorCodes.UnknownEffect));
                continue;
            }

            var refused = _state.Refusals.Refuse(entry.Span,
                $"a row names each effect by its bare name, and `{entry.Span.File.Slice(entry.Span.Span)}` is not one",
                "A qualified effect is not delivered yet; write `effect Log`.", ErrorCodes.NotDelivered);
            foreach (var segment in entry.Segments)
            {
                _state.Write(segment.Symbol, refused);
            }
        }
    }

    /// <summary>
    /// Declares each type parameter of <paramref name="generics"/> in <paramref name="scope"/>, and resolves the type of
    /// each value parameter among them, as `Size` of `size: Size`. One declared twice is refused: it declares its own
    /// symbol, which no name reaches.
    /// </summary>
    private void Declare(HirParameterList<HirTypeParameter>? generics, Token? owner, Scope scope)
    {
        _state.BindOnce(generics?.Parameters ?? [], scope, parameter =>
        {
            if (parameter.Type is { } type)
            {
                _types.Value(type, scope);
            }

            return _state.TypeParameter(parameter);
        }, parameter => _state.Refusals.Refuse(parameter.Span, parameter.Name, $"`{owner?.Text}` declares the type parameter `{parameter.Name.Text}` twice",
            "Give each type parameter its own name.", ErrorCodes.TypeParameterTwice));
    }

    /// <summary>
    /// The fields of <paramref name="trait"/>, each the type of its value, which <paramref name="scope"/> reads. A field
    /// whose name a type parameter or an earlier field of the trait bears is refused: each part of a type has one name.
    /// </summary>
    private void Fields(HirTrait trait, Scope scope)
    {
        var named = new HashSet<string>((trait.Head.Generics?.Parameters ?? []).Select(parameter => parameter.Name.Text), StringComparer.Ordinal);
        foreach (var field in trait.Fields)
        {
            _types.Value(field.Type!, scope);
            if (!named.Add(field.Name.Text))
            {
                _state.Refusals.Refuse(field.Span, field.Name, $"`{trait.Head.Name.Text}` declares `{field.Name.Text}` twice",
                    "Give each type parameter and each field of a trait its own name.", ErrorCodes.TypeParameterTwice);
            }
        }
    }

    /// <summary>The types of the fields of a record or a variant, which <paramref name="scope"/> reads; each field's symbol is its declaration's.</summary>
    private void Fields(IHirRecord record, Scope scope)
    {
        foreach (var field in record.Fields?.Parameters ?? [])
        {
            _types.Value(field.Type, scope);
        }
    }

    /// <summary>The traits a trait composes.</summary>
    private void Composes(HirComposes? composes, Token owner, Scope scope)
    {
        foreach (var trait in composes?.Traits ?? [])
        {
            _types.Trait(trait, scope, named => _state.Refusals.Refuse(named.Span, named.Name,
                $"`{owner.Text}` composes `{named.Name.Text}`, which no stdlib unit declares", "Compose a declared trait.", ErrorCodes.UnknownComposedTrait));
        }
    }

    /// <summary>
    /// Each type argument of an operator's trait that names no type, as `A`, which the operator declares there; any
    /// other is read as a type where it is resolved.
    /// </summary>
    private void Implicit(HirType trait, Scope scope)
    {
        foreach (var argument in (trait as HirNamedType)?.Arguments ?? [])
        {
            if (argument is HirNamedType { Arguments: null } named && _types.Of(named, scope) is null)
            {
                scope.Bind(named.Name.Text, new TypeParameterSymbol(named, named.Name));
            }
        }
    }

    /// <summary>The value or the type of an operator's <paramref name="attribute"/>, which <paramref name="owner"/> writes.</summary>
    private void Attribute(HirAttribute attribute, Scope scope, OperatorSymbol owner)
    {
        if (attribute is HirValueAttribute value)
        {
            _bodies.Expression(value.Value, scope, owner);
        }
        else if (attribute is HirTypeAttribute type)
        {
            _types.Value(type.Type, scope);
        }
    }
}
