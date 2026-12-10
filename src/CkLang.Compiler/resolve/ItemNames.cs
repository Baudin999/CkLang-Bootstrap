using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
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
        var scope = Scope.Root(file);
        foreach (var (name, function) in modules.Functions(state.Module(file)))
        {
            scope.Bind(name, function);
        }

        foreach (var constant in modules.Constants(state.Module(file)))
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
        if (module.Effects.Count > 0)
        {
            var provides = new List<Symbol>();
            foreach (var effect in module.Effects)
            {
                var provided = Effect(_state, _reader, module.Span, effect);
                if (provided is null)
                {
                    provided = _state.Refusals.Refuse(module.Span, effect, $"`{module.Name.Text}` provides `{effect.Text}`, which is no effect", EffectHelp,
                        ErrorCodes.UnknownEffect);
                }

                provides.Add(provided);
            }

            _state.Write(module.Provides, provides);
        }

        if (_state.Declarations.Mock(_state.Module(_reader)) is { } mock)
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

    public bool VisitFn(HirFn fn)
    {
        Answer(fn);
        RequireOperation(fn);
        return Function(fn, _file, taken: []);
    }

    /// <summary>
    /// <paramref name="fn"/>, a function of its module that names an effect before its name, answers an operation of that
    /// effect: the name says it does. A mock's function is held to its operation where its mock is checked.
    /// </summary>
    private void RequireOperation(HirFn fn)
    {
        if (fn.Answers is not { } named)
        {
            return;
        }

        if (_state.Read(fn.Answered) is not EffectSymbol effect)
        {
            return;
        }

        if (effect.Operations.Any(operation => operation.Operation.Name.Text == fn.Name.Text))
        {
            return;
        }

        _state.Refusals.Refuse(fn.Span, fn.Name, $"`{fn.Key}` names the effect `{named.Text}`, which declares no operation `{fn.Name.Text}`",
            $"Write `fn {fn.Name.Text}` alone for a function of its own, or the name of an operation of `{named.Text}`.", ErrorCodes.AnswersUnprovidedEffect);
    }

    /// <summary>
    /// The effect <paramref name="fn"/>, a function of its module or of its module's mock, names before its name, which
    /// must be one of the several its module provides; and, in a module that provides several, an operation it answers
    /// names its effect so. A module that provides one effect, or none, names none: its functions answer that one effect
    /// by their names alone.
    /// </summary>
    private void Answer(HirFn fn)
    {
        var module = _reader.Module;
        if (fn.Answers is not { } named)
        {
            RequireAnswered(fn);
            return;
        }

        var at = -1;
        for (var index = 0; index < module.Effects.Count; index++)
        {
            if (module.Effects[index].Text == named.Text)
            {
                at = index;
            }
        }

        if (at < 0)
        {
            _state.Write(fn.Answered, _state.Refusals.Refuse(fn.Span, named, $"`{fn.Key}` names the effect `{named.Text}`, which `{module.Name.Text}` does not provide",
                $"Name an effect `{module.Name.Text}` provides, as its `mod` line lists them, or write `fn {fn.Name.Text}` alone.", ErrorCodes.AnswersUnprovidedEffect));
            return;
        }

        var provided = _state.Read(module.Provides)[at];
        _state.Write(fn.Answered, provided);
        if (module.Effects.Count == 1)
        {
            _state.Refusals.Refuse(fn.Span, named, $"`{module.Name.Text}` provides `{named.Text}` alone, so `{fn.Key}` names no effect",
                $"Write `fn {fn.Name.Text}`: a function of a module that provides one effect answers its operation by its name alone.",
                ErrorCodes.AnswersTheOneEffect);
        }
    }

    /// <summary>
    /// In a module that provides several effects, <paramref name="fn"/>, which names no effect before its name, bears the
    /// name of no operation of them: each operation is answered as `fn File::remove`, so two effects may share a name.
    /// </summary>
    private void RequireAnswered(HirFn fn)
    {
        var module = _reader.Module;
        if (module.Effects.Count < 2)
        {
            return;
        }

        foreach (var effect in _state.Read(module.Provides).OfType<EffectSymbol>())
        {
            if (effect.Operations.Any(operation => operation.Operation.Name.Text == fn.Name.Text))
            {
                _state.Refusals.Refuse(fn.Span, fn.Name, $"`{module.Name.Text}` provides several effects, and `{fn.Name.Text}` names none, though `{effect.Effect.Name.Text}` declares the operation",
                    $"Write `fn {effect.Effect.Name.Text}::{fn.Name.Text}`: a module that provides several effects names the effect of each operation it answers.",
                    ErrorCodes.UnansweredOperation);
                return;
            }
        }
    }

    /// <summary><paramref name="fn"/>, which answers no operation of its module, names no effect before its name.</summary>
    private void Unanswering(HirFn fn)
    {
        if (fn.Answers is not { } named)
        {
            return;
        }

        _state.Write(fn.Answered, _state.Refusals.Refuse(fn.Span, named, $"`{fn.Key}` names the effect `{named.Text}`, and answers no operation where it stands",
            $"Write `fn {fn.Name.Text}`: only a function of a module that provides several effects, or of its mock, names the effect it answers.",
            ErrorCodes.AnswersUnprovidedEffect));
    }

    public bool VisitConst(HirConst constant)
    {
        var symbol = _state.Read(constant.Declares);
        _types.Value(constant.Type, _file, TypePlace.Setting);
        _bodies.Expression(constant.Value, _file, symbol);
        return true;
    }

    /// <summary>The config file's value, of the record its type names, which the config file declares.</summary>
    public bool VisitConfig(HirConfig config)
    {
        _types.Value(config.Type, _file, TypePlace.Setting);
        _bodies.Data(config.Value, _file);
        return true;
    }

    /// <summary>
    /// A record: its type parameters, and its fields' types, which read them; the types of a state's fields, which a
    /// `let` writes, are set.
    /// </summary>
    public bool VisitRecordDecl(HirRecordDecl record)
    {
        var scope = _file.Inner();
        Declare(record.Head.Generics, record.Name, scope);
        var place = TypePlace.Naming;
        if (record.State)
        {
            place = TypePlace.Setting;
        }

        Fields(record, scope, place);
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

            Fields(variant, listed, TypePlace.Naming);
        }

        return true;
    }

    public bool VisitEffect(HirEffect effect)
    {
        foreach (var operation in effect.Operations)
        {
            Unanswering(operation);
            Function(operation, _file, taken: []);
        }

        return true;
    }

    public bool VisitTrait(HirTrait trait)
    {
        var scope = _file.Inner();
        Declare(trait.Head.Generics, trait.Head.Name, scope);
        Guards(trait.Where, scope, trait.Head.Generics?.Parameters ?? [], trait.Head.Name.Text, taken: [], binds: false);
        _state.Refusals.NoBounds(trait.Where);
        Fields(trait, scope);
        Composes(trait.Composes, trait.Head.Name, scope);
        foreach (var method in trait.Methods)
        {
            Unanswering(method);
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
            Unanswering(method);
            Function(method, scope, taken: _state.Read(impl.Bound));
        }

        return true;
    }

    /// <summary>
    /// The head of <paramref name="impl"/>, read once, here or by a part that asks which traits a type implements: its
    /// type parameters, its `where` and the trait it implements, in the scope it answers, which its methods read. The
    /// trait's arguments read as a parameter's type does: a fresh name that stands alone binds a parameter of the impl,
    /// a value parameter where a part gives it, as `p` of `impl Ord&lt;Decimal&lt;places: p&gt;&gt;`, and a type
    /// parameter where a type stands, as `E` of `impl Cut&lt;List&lt;E, size: m&gt;&gt;`, which every method of it
    /// takes. A guard of its `where` guards the name its head binds, as <see cref="Guards"/> says.
    /// </summary>
    private Scope Head(HirImpl impl)
    {
        var scope = _file.Inner();
        foreach (var field in impl.State?.Fields ?? [])
        {
            _state.Bind(scope, field.Span, field.Name, _state.Read(field.Declares));
        }

        var bound = new List<HirTypeParameter>();
        var waiting = Guards(impl.Where, scope, own: [], owner: null, taken: [], binds: true);
        var guarded = new List<TypeParameterSymbol>();
        var reading = TypePlace.Reading((named, part) => Bind(named, part, scope, bound, waiting, guarded), Parted(waiting));
        _types.Trait(impl.Trait, scope, reading, trait => _state.Refusals.Refuse(trait.Span, trait.Name, $"`{trait.Name.Text}` is no trait",
            "Implement a trait the program or the stdlib declares.", ErrorCodes.ImplOfNoTrait));
        if (impl.Trait is not HirNamedType)
        {
            _state.Refusals.Refuse(impl.Trait.Span, $"`{impl.Written}` names no trait: an impl implements a trait at its types",
                "Implement a trait the program or the stdlib declares, as `impl Area<Square> { … }`.", ErrorCodes.ImplOfNoTrait);
        }

        Settle(waiting, scope, owner: null, bound);
        _state.Write(impl.Bound, bound);
        _state.Refusals.NoBounds(impl.Where);
        return scope;
    }

    /// <summary>
    /// Refuses each parameter <paramref name="generics"/>, the `&lt;…&gt;` of <paramref name="owner"/>, declares that
    /// one of <paramref name="patterns"/> names where it stands alone, as `T` of `fn f&lt;T&gt;(x: T)` or `n` of
    /// `fn slots&lt;n: Size&gt;(c: List&lt;Int, size: n&gt;)`: a type that reads binds such a name, so `&lt;…&gt;`
    /// declares only what nothing there gives, as `n` of `fn cut&lt;n: Size&gt;`, which the caller passes. A name inside a size operation stands alone nowhere. Each
    /// pattern comes with how a message names it, as "its parameter `c: List&lt;T, size: n&gt;`".
    /// </summary>
    private void Pinned(HirParameterList<HirTypeParameter>? generics, IReadOnlyList<(HirType Type, string Shown)> patterns, string owner)
    {
        var given = new Dictionary<string, string>(StringComparer.Ordinal);
        foreach (var (type, shown) in patterns)
        {
            var computed = new HashSet<HirNode>(ReferenceEqualityComparer.Instance);
            foreach (var operation in type.Nodes.OfType<HirSizeOperation>())
            {
                computed.UnionWith(operation.Nodes);
            }

            foreach (var node in type.Nodes)
            {
                if (node is HirNamedType { Through: [], Arguments: null } named && !computed.Contains(named))
                {
                    given.TryAdd(named.Name.Text, shown);
                }
            }
        }

        foreach (var parameter in generics?.Parameters ?? [])
        {
            if (!given.TryGetValue(parameter.Name.Text, out var shown))
            {
                continue;
            }

            var name = parameter.Name.Text;
            _state.Refusals.Refuse(parameter.Span, parameter.Name, $"{owner} declares `{name}`, which {shown} binds where it stands alone",
                $"Drop `{Spans.Text(parameter.Span)}` from the `<…>` of {owner}: {shown} binds `{name}`.", ErrorCodes.BoundTwice);
        }
    }

    /// <summary>The type of <paramref name="parameter"/>, a pattern, and how a message names it, as "its parameter `c: List&lt;T, size: n&gt;`".</summary>
    private static (HirType Type, string Shown) Shown(HirValueParameter parameter) =>
        (parameter.Type, $"its parameter `{parameter.Name.Text}: {HirPrinter.Written(parameter.Type)}`");

    /// <summary>
    /// A mock, which only a module that provides an effect holds: each field of its state, its value, then bound by its
    /// name in the scope of the mock, so its functions read and write it bare; then each function. Its type is its
    /// record's field's, which the record resolves.
    /// </summary>
    public bool VisitMock(HirMock mock)
    {
        if (_reader.Module.Effects.Count == 0)
        {
            _state.Refusals.Refuse(mock.Span, $"`{_state.Module(_reader)}` holds a mock but provides no effect, so no operation reaches it",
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
            Answer(function);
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
        _types.Value(alias.Target, scope, TypePlace.Naming);
    }

    /// <summary>A distinct type: its representation, read in a scope that holds the parameters its head declares, and each trait it derives.</summary>
    public bool VisitDistinct(HirDistinct distinct)
    {
        var scope = _file.Inner();
        Declare(distinct.Head.Generics, distinct.Name, scope);
        _types.Value(distinct.Representation, scope, TypePlace.Naming);
        if (distinct.Derive is HirDeriveTraits derived)
        {
            Traits(derived.Traits, _file, trait => _state.Refusals.Refuse(trait.Span, trait.Name,
                $"`{distinct.Name.Text}` derives `{trait.Name.Text}`, which is no trait",
                "Derive a trait the program or the stdlib declares and the representation has.", ErrorCodes.DeriveOfNoTrait));
        }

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
                _types.Trait(witness.Type, scope, TypePlace.Naming, trait => _state.Refusals.Refuse(trait.Span, trait.Name,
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

        Pinned(signature.Generics, [.. signature.Parameters.Parameters.Select(Shown)], $"`{fn.Name.Text}`");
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
    /// parameter of a name is refused: it declares its own symbol, which no name reaches. Its `where` guards the type
    /// parameters of <paramref name="own"/>, and none of its impl's, <paramref name="taken"/>. Where
    /// <paramref name="bound"/> is given, its parameters' types read what they are given, and bind a value parameter
    /// where they first name it, as <see cref="TypeNames.Pattern"/> says, and a parameter's type that names a trait
    /// stands for a type parameter of its own, guarded by the trait; each type parameter a trait guards holds each
    /// field of the trait as a value parameter of the function, as <see cref="Fielded"/> declares them. Each joins
    /// <paramref name="bound"/>. A name its `where` guards is defined where a parameter's type first names it, never by
    /// the guard, which guards it from there on. All of them are read before any parameter is bound, so a parameter
    /// never takes the name of a value parameter one binds, and before its bounds, which compare the value parameters
    /// they bind as well as those it declares, as `n` of `where n >= 2`.
    /// </summary>
    private Scope Signature(HirSignature signature, Scope scope, IReadOnlyList<HirTypeParameter> own, IReadOnlyList<HirTypeParameter> taken,
        string owner, OwnerSymbol function, List<HirTypeParameter>? bound)
    {
        var waiting = Guards(signature.Where, scope, own, owner, taken, binds: bound is not null);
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
                _types.Value(parameter.Type, scope, TypePlace.Naming);
            }
            else
            {
                _types.Pattern(parameter.Type, scope, (named, part) => Bind(named, part, scope, bound, waiting, guarded),
                    (named, trait) => Stand(named, trait, bound, guarded), Parted(waiting));
            }
        }

        if (bound is not null)
        {
            Settle(waiting, scope, owner, bound);
        }

        foreach (var symbol in guarded)
        {
            Fielded(symbol, bound!);
        }

        Bounds(signature.Where, scope);
        var body = scope.Inner();
        _state.BindOnce(signature.Parameters.Parameters, body, parameter =>
        {
            _state.Write(parameter.Owner, function);
            return _state.Write(parameter.Symbol, new ParameterSymbol(parameter));
        }, parameter => _state.Refusals.Parameter(parameter, $"`{owner}`"));

        _types.Value(signature.Returns, scope, TypePlace.Setting);
        return body;
    }

    /// <summary>
    /// The parameter <paramref name="name"/>, written at <paramref name="at"/>, declares where a parameter's type, an
    /// impl's head or a guard first names it: a value parameter where it gives <paramref name="part"/>, the parameter
    /// of the type whose type it is of, as `n` of `String&lt;size: n&gt;`, and a type parameter where
    /// <paramref name="part"/> is null, as `T` of `x: T`. It is bound in <paramref name="scope"/>, the scope of its
    /// function's or its impl's type parameters, so each later type that names it reads it, and joins
    /// <paramref name="bound"/>, the parameters they bind.
    /// </summary>
    private Symbol Bind(HirSpan at, Token name, HirTypeParameter? part, Scope scope, List<HirTypeParameter> bound)
    {
        var parameter = new HirTypeParameter(at, name, type: null) { Binds = part };
        var symbol = _state.Write(parameter.Symbol, new TypeParameterSymbol(parameter, name));
        _state.Bind(scope, at, name, symbol);
        bound.Add(parameter);
        return symbol;
    }

    /// <summary>
    /// The parameter <paramref name="named"/> declares where a parameter's type or an impl's head first names it, as
    /// <see cref="Bind(HirSpan, Token, HirTypeParameter?, Scope, List{HirTypeParameter})"/> says; a type parameter a
    /// guard of <paramref name="waiting"/> names is guarded there, before the parts it is given are read, and holds its
    /// traits' fields, so `n` of `C&lt;size: n&gt;` names the one `C` holds for `size`.
    /// </summary>
    private Symbol Bind(HirNamedType named, HirTypeParameter? part, Scope scope, List<HirTypeParameter> bound, List<HirGuard> waiting,
        List<TypeParameterSymbol> guarded)
    {
        var symbol = Bind(named.Span, named.Name, part, scope, bound);
        var guard = waiting.FirstOrDefault(guard => guard.Name.Text == named.Name.Text);
        if (part is null && guard is not null && symbol is TypeParameterSymbol parameter)
        {
            waiting.Remove(guard);
            Guard(guard, parameter, scope, guarded);
        }

        return symbol;
    }

    /// <summary>The names the guards of <paramref name="waiting"/> name, each of which a pattern binds with the parts its traits give it.</summary>
    private static HashSet<string> Parted(IReadOnlyList<HirGuard> waiting) => [.. waiting.Select(guard => guard.Name.Text)];

    /// <summary>
    /// Each guard of <paramref name="waiting"/> no parameter's type or impl's head took where it bound the name guarded:
    /// one of a name they bound some other way, a second guard or one of a value parameter, names what they bound. A
    /// guard of a name none of them names is refused: a guard guards what a pattern defines, and defines nothing.
    /// </summary>
    private void Settle(IReadOnlyList<HirGuard> waiting, Scope scope, string? owner, List<HirTypeParameter> bound)
    {
        foreach (var guard in waiting)
        {
            var defined = bound.FirstOrDefault(parameter => parameter.Name.Text == guard.Name.Text);
            if (defined is not null)
            {
                _state.Write(guard.Symbol, _state.Read(defined.Symbol));
                Types(guard, scope);
                continue;
            }

            var name = guard.Name.Text;
            var message = $"`{owner}` guards `{name}`, which none of its parameters' types names, so the guard guards nothing";
            var help = $"Name `{name}` in a parameter's type, where it binds, as `x: {name}`, or drop the guard.";
            if (owner is null)
            {
                message = $"the impl guards `{name}`, which its head never names, so the guard guards nothing";
                help = $"Name `{name}` in the impl's head, where it binds, or drop the guard.";
            }

            _state.Write(guard.Symbol, _state.Refusals.Refuse(guard.Span, guard.Name, message, help, ErrorCodes.GuardOfNothing));
            Types(guard, scope);
        }
    }

    /// <summary>
    /// <paramref name="guard"/> guards <paramref name="parameter"/>, the type parameter defined for its name, which
    /// holds the fields of the traits it lists from here on, and joins <paramref name="guarded"/>.
    /// </summary>
    private void Guard(HirGuard guard, TypeParameterSymbol parameter, Scope scope, List<TypeParameterSymbol> guarded)
    {
        _state.Write<Symbol>(guard.Symbol, parameter);
        _state.Guard(parameter, Types(guard, scope));
        _state.Hold(parameter);
        guarded.Add(parameter);
    }

    /// <summary>
    /// The type parameter <paramref name="guard"/> guards: one of <paramref name="own"/>; else refused, a type parameter
    /// of the impl, <paramref name="taken"/>, as one.
    /// </summary>
    private Symbol Guarded(HirGuard guard, Scope scope, IReadOnlyList<HirTypeParameter> own, string? owner, IReadOnlyList<HirTypeParameter> taken)
    {
        var name = guard.Name;
        if (own.Any(parameter => parameter.Name.Text == name.Text) && scope.Type(name.Text) is { } parameter)
        {
            return parameter;
        }

        if (taken.Any(parameter => parameter.Name.Text == name.Text))
        {
            return _state.Refusals.Refuse(guard.Span, name, $"`{name.Text}` is a type parameter of the impl, so the `where` of `{owner}` cannot guard it",
                $"Guard a type parameter of `{owner}`, or test `{name.Text}` on an arm, as in `| Some(t) where {name.Text} is Area => …`.",
                ErrorCodes.UnknownType);
        }

        var message = $"`{name.Text}` is no type parameter of `{owner}`, so it takes no guard";
        if (owner is null)
        {
            message = $"`{name.Text}` is no type parameter here, so it takes no guard";
        }

        return _state.Refusals.Refuse(guard.Span, name, message, "Guard a type parameter, as in `where T is i32 or i64`.", ErrorCodes.UnknownType);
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
    /// The guards of a `where`, whose types each name a type or a trait: each names one of <paramref name="own"/>, the
    /// type parameters of <paramref name="owner"/>, which it guards once; or, where <paramref name="binds"/>, a name that
    /// names nothing yet, which a parameter's type or an impl's head defines, as `T` of `fn f(x: T) where T is i32`.
    /// Those wait, in order, for <see cref="Settle"/>. A method's `where` guards none of <paramref name="taken"/>, the
    /// type parameters of its impl.
    /// </summary>
    private List<HirGuard> Guards(HirWhere? where, Scope scope, IReadOnlyList<HirTypeParameter> own, string? owner, IReadOnlyList<HirTypeParameter> taken,
        bool binds)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        var waiting = new List<HirGuard>();
        foreach (var guard in where?.Guards ?? [])
        {
            if (binds && Waits(guard, scope, own, taken))
            {
                Twice(guard, seen, owner);
                waiting.Add(guard);
                continue;
            }

            var guarded = _state.Write(guard.Symbol, Guarded(guard, scope, own, owner, taken));
            var traits = Types(guard, scope);
            if (guarded is not TypeParameterSymbol parameter)
            {
                continue;
            }

            Twice(guard, seen, owner);
            _state.Guard(parameter, traits);
        }

        return waiting;
    }

    /// <summary>
    /// Reads the types <paramref name="guard"/> lists, each a type or a trait, in <paramref name="scope"/>, which holds
    /// the name it guards, so a trait it applies may name it, as `Add&lt;T, T, T&gt;`; answers the traits among them.
    /// </summary>
    private List<TraitSymbol> Types(HirGuard guard, Scope scope)
    {
        _types.Guard(guard.First, scope);
        foreach (var joined in guard.Joined)
        {
            _types.Guard(joined.Type, scope);
        }

        return Traits(guard);
    }

    /// <summary>
    /// Whether <paramref name="guard"/> names a name that names nothing yet, and no type parameter of its owner,
    /// <paramref name="own"/>, nor of its impl, <paramref name="taken"/>: a parameter's type or an impl's head defines it.
    /// </summary>
    private bool Waits(HirGuard guard, Scope scope, IReadOnlyList<HirTypeParameter> own, IReadOnlyList<HirTypeParameter> taken)
    {
        var text = guard.Name.Text;
        if (own.Any(parameter => parameter.Name.Text == text))
        {
            return false;
        }

        if (taken.Any(parameter => parameter.Name.Text == text))
        {
            return false;
        }

        return _types.Binds(text, scope);
    }

    /// <summary>Refuses <paramref name="guard"/> when a guard of one `where` before it, which <paramref name="seen"/> holds, guards its name.</summary>
    private void Twice(HirGuard guard, HashSet<string> seen, string? owner)
    {
        var name = guard.Name;
        if (seen.Add(name.Text))
        {
            return;
        }

        var who = $"`{owner}`";
        if (owner is null)
        {
            who = "the impl";
        }

        _state.Refusals.Refuse(guard.Span, name, $"{who} guards `{name.Text}` twice", $"Join every type `{name.Text}` may take in one guard with `or`.",
            ErrorCodes.GuardTwice);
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
    private void Declare(HirParameterList<HirTypeParameter>? generics, Token owner, Scope scope)
    {
        _state.BindOnce(generics?.Parameters ?? [], scope, parameter =>
        {
            if (parameter.Type is { } type)
            {
                _types.Value(type, scope, TypePlace.Naming);
            }

            return _state.TypeParameter(parameter);
        }, parameter => _state.Refusals.Refuse(parameter.Span, parameter.Name, $"`{owner.Text}` declares the type parameter `{parameter.Name.Text}` twice",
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
            _types.Value(field.Type!, scope, TypePlace.Naming);
            if (!named.Add(field.Name.Text))
            {
                _state.Refusals.Refuse(field.Span, field.Name, $"`{trait.Head.Name.Text}` declares `{field.Name.Text}` twice",
                    "Give each type parameter and each field of a trait its own name.", ErrorCodes.TypeParameterTwice);
            }
        }
    }

    /// <summary>
    /// The types of the fields of a record or a variant, written at <paramref name="place"/>, which
    /// <paramref name="scope"/> reads; each field's symbol is its declaration's.
    /// </summary>
    private void Fields(IHirRecord record, Scope scope, TypePlace place)
    {
        foreach (var field in record.Fields?.Parameters ?? [])
        {
            _types.Value(field.Type, scope, place);
        }
    }

    /// <summary>The traits a trait composes.</summary>
    private void Composes(HirTraitList? composes, Token owner, Scope scope)
    {
        if (composes is null)
        {
            return;
        }

        Traits(composes, scope, named => _state.Refusals.Refuse(named.Span, named.Name,
            $"`{owner.Text}` composes `{named.Name.Text}`, which no stdlib unit declares", "Compose a declared trait.", ErrorCodes.UnknownComposedTrait));
    }

    /// <summary>Each trait of <paramref name="traits"/>, read in <paramref name="scope"/>, refused by <paramref name="unknown"/> when its name is no trait.</summary>
    private void Traits(HirTraitList traits, Scope scope, Func<HirNamedType, UnresolvedSymbol> unknown)
    {
        foreach (var trait in traits.Traits)
        {
            _types.Trait(trait, scope, TypePlace.Naming, unknown);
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
            _types.Value(type.Type, scope, TypePlace.Naming);
        }
    }
}
