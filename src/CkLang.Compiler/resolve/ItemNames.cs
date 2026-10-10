using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// Resolves the names of every item of one file: the types and traits its declarations write, the type parameters
/// they declare, and through <see cref="BodyNames"/> every body. The functions of the file's module are its outermost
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

    private ItemNames(ResolverState state, HirSide side, Scope file)
    {
        _state = state;
        _types = new TypeNames(state);
        _bodies = new BodyNames(state, _types, side);
        _file = file;
    }

    /// <summary>Resolves every name of <paramref name="file"/>, whose paths name the modules of its own side.</summary>
    public static void File(ResolverState state, HirFile file)
    {
        var modules = state.Declarations.Modules(file.Side);
        var module = file.Module;
        if (module.Effect is { } effect)
        {
            state.Write(module.Provides, (Symbol?)state.Declarations.Effect(effect.Text) ?? state.Refusals.Refuse(module.Span, effect,
                $"`{module.Name.Text}` provides `{effect.Text}`, which is no effect", EffectHelp, ErrorCodes.UnknownEffect));
        }

        var scope = Scope.Root();
        foreach (var function in modules.Functions(module.Name.Text))
        {
            scope.Bind(function.Function.Name.Text, function);
        }

        var items = new ItemNames(state, file.Side, scope);
        foreach (var item in file.Items)
        {
            item.Accept(items);
        }
    }

    /// <summary>The effect and the module each binding of the config file names, from the project's; it binds each effect once.</summary>
    public static void Config(ResolverState state, HirConfig config, ModuleTable project)
    {
        var bound = new HashSet<string>(StringComparer.Ordinal);
        foreach (var binding in config.Bindings)
        {
            var effect = state.Declarations.Effect(binding.Effect.Text);
            var provider = project.Module(binding.Provider.Text);
            var refused = effect is null || provider is null
                ? state.Refusals.Refuse(binding.Span, binding.Provider, $"`{binding.Provider.Text}` does not provide `{binding.Effect.Text}`; no module does",
                    $"Bind a module declared `provides {binding.Effect.Text}`.")
                : null;
            if (refused is null && !bound.Add(binding.Effect.Text))
            {
                state.Refusals.Refuse(binding.Span, binding.Effect, $"{Path.GetFileName(config.Span.File.Path)} binds `{binding.Effect.Text}` twice",
                    "Choose one provider per effect.");
            }

            state.Write(binding.EffectSymbol, (Symbol?)effect ?? refused!);
            state.Write(binding.ProviderSymbol, (Symbol?)provider ?? refused!);
        }
    }

    public bool VisitFn(HirFn fn) => Function(fn, _file, owned: null);

    public bool VisitConst(HirConst constant)
    {
        var symbol = new ConstSymbol(constant);
        _state.Write<Symbol>(constant.Binding.Symbol, symbol);
        _state.Write(constant.Binding.Owner, null);
        _types.Value(constant.Binding.Type, _file);
        _bodies.Expression(constant.Binding.Value, _file, symbol);
        return true;
    }

    /// <summary>A record, which declares no type parameters, and its fields' types.</summary>
    public bool VisitRecordDecl(HirRecordDecl record)
    {
        Fields(record, _file);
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
            Function(operation, _file, owned: null);
        }

        return true;
    }

    public bool VisitTrait(HirTrait trait)
    {
        var scope = _file.Inner();
        Declare(trait.Head.Generics, trait.Head.Name, scope);
        Composes(trait.Composes, trait.Head.Name, scope);
        foreach (var method in trait.Methods)
        {
            Function(method, scope, owned: null);
        }

        return true;
    }

    public bool VisitImpl(HirImpl impl)
    {
        var scope = _file.Inner();
        var generics = impl.Generics?.Parameters ?? [];
        Declare(impl.Generics, impl.Trait is HirNamedType named ? named.Name : null, scope);
        _types.Trait(impl.Trait, scope, trait => _state.Refusals.Refuse(trait.Span, trait.Name, $"`{trait.Name.Text}` is no trait",
            "Implement a trait the program or the stdlib declares."));
        Guards(impl.Where, scope, generics, owner: null);
        foreach (var method in impl.Methods)
        {
            Function(method, scope, owned: generics);
        }

        return true;
    }

    public bool VisitLeaf(HirLeaf leaf)
    {
        Attributes(leaf.Attributes, _file, _state.Read(leaf.Declares));
        return true;
    }

    public bool VisitAlias(HirAlias alias)
    {
        _types.Value(alias.Target, _file);
        return true;
    }

    public bool VisitNewtype(HirNewtype newtype)
    {
        var scope = _file.Inner();
        Declare(newtype.Head.Generics, newtype.Head.Name, scope);
        Composes(newtype.Composes, newtype.Head.Name, scope);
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
                    "Declare the trait in Prelude.ck, or name a declared one."));
            }
            else
            {
                Attributes([attribute], scope, function);
            }
        }

        var body = Signature(declaration.Signature, scope, own: [], owner: glyph, function);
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
    /// A function, an operation or a method, inside <paramref name="outer"/>: its own type parameters, or the impl's it
    /// takes, <paramref name="owned"/>, are those its `where` may guard.
    /// </summary>
    private bool Function(HirFn fn, Scope outer, IReadOnlyList<HirTypeParameter>? owned)
    {
        var scope = outer.Inner();
        var signature = fn.Signature;
        var function = _state.Read(fn.Declares);
        Declare(signature.Generics, fn.Name, scope);
        var body = Signature(signature, scope, signature.Generics?.Parameters ?? owned ?? [], fn.Name.Text, function);
        Row(signature.Row, fn.Name, function);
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
    /// its own symbol, which no name reaches. Its `where` guards the type parameters of <paramref name="own"/>.
    /// </summary>
    private Scope Signature(HirSignature signature, Scope scope, IReadOnlyList<HirTypeParameter> own, string owner, OwnerSymbol function)
    {
        Guards(signature.Where, scope, own, owner);
        var body = scope.Inner();
        _state.BindOnce(signature.Parameters.Parameters, body, parameter =>
        {
            _types.Value(parameter.Type, scope);
            _state.Write(parameter.Owner, function);
            return _state.Write(parameter.Symbol, new ParameterSymbol(parameter));
        }, parameter => _state.Refusals.Parameter(parameter, $"`{owner}`"));

        _types.Value(signature.Returns, scope);
        return body;
    }

    /// <summary>
    /// The guards of a `where`: each names one of <paramref name="own"/>, the type parameters of
    /// <paramref name="owner"/>, and guards it once, and each type it lists is a type or a trait.
    /// </summary>
    private void Guards(HirWhere? where, Scope scope, IReadOnlyList<HirTypeParameter> own, string? owner)
    {
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var guard in where?.Guards ?? [])
        {
            var name = guard.Name;
            var guarded = _state.Write(guard.Symbol, own.Any(parameter => parameter.Name.Text == name.Text) && scope.Type(name.Text) is { } parameter
                ? parameter
                : _state.Refusals.Refuse(guard.Span, name, owner is null
                    ? $"`{name.Text}` is no type parameter here, so it takes no guard"
                    : $"`{name.Text}` is no type parameter of `{owner}`, so it takes no guard",
                    $"Guard a type parameter it declares, as in `where T is i32 or i64`.", ErrorCodes.UnknownType));
            if (guarded is TypeParameterSymbol && !seen.Add(name.Text))
            {
                _state.Refusals.Refuse(guard.Span, name, $"{(owner is null ? "the impl" : $"`{owner}`")} guards `{name.Text}` twice",
                    $"Join every type `{name.Text}` may take in one guard with `or`.");
            }
            _types.Guard(guard.First, scope);
            foreach (var joined in guard.Joined)
            {
                _types.Guard(joined.Type, scope);
            }
        }
    }

    /// <summary>Each effect a row names by its bare name, which the project declares.</summary>
    private void Row(HirEffectRow? row, Token name, OwnerSymbol function)
    {
        foreach (var entry in row?.Effects ?? [])
        {
            if (entry is HirName named)
            {
                _state.Write(named.Symbol, (Symbol?)_state.Declarations.Effect(named.Name.Text) ?? _state.Refusals.Refuse(named.Span, named.Name,
                    $"`{name.Text}` names `{named.Name.Text}` in its row, which is no effect", EffectHelp, ErrorCodes.UnknownEffect));
            }
            else if (entry is HirPath path)
            {
                var refused = _state.Refusals.Refuse(path.Span,
                    $"a row names each effect by its bare name, and `{path.Span.File.Slice(path.Span.Span)}` is not one",
                    "A qualified effect is not delivered yet; write `effect Log`.");
                foreach (var segment in path.Segments)
                {
                    _state.Write(segment.Symbol, refused);
                    _types.Arguments(segment.Arguments, _file);
                }
            }
            else
            {
                _bodies.Expression(entry, _file, function);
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

            return _state.Write(parameter.Symbol, new TypeParameterSymbol(parameter, parameter.Name));
        }, parameter => _state.Refusals.Refuse(parameter.Span, parameter.Name, $"`{owner?.Text}` declares the type parameter `{parameter.Name.Text}` twice",
            "Give each type parameter its own name."));
    }

    /// <summary>The types of the fields of a record or a variant, which <paramref name="scope"/> reads; each field's symbol is its declaration's.</summary>
    private void Fields(IHirRecord record, Scope scope)
    {
        foreach (var field in record.Fields?.Parameters ?? [])
        {
            _types.Value(field.Type, scope);
        }
    }

    /// <summary>The traits a trait or a newtype composes.</summary>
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

    /// <summary>The value or the type of each of <paramref name="attributes"/>, which <paramref name="owner"/> writes.</summary>
    private void Attributes(IEnumerable<HirAttribute> attributes, Scope scope, OwnerSymbol owner)
    {
        foreach (var attribute in attributes)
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
}
