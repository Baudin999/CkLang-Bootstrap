using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>What every part of one resolution shares: the phase it writes its slots with, the names every file sees, and its refusals.</summary>
public sealed class ResolverState(HirPhase phase, Declarations declarations, Refusals refusals)
{
    public Declarations Declarations { get; } = declarations;

    public Refusals Refusals { get; } = refusals;

    /// <summary>Each alias whose target is not read yet, with how its own file reads it.</summary>
    private readonly Dictionary<HirAlias, Action> _unread = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each impl whose head is not read yet, with how its own file reads it.</summary>
    private readonly Dictionary<HirImpl, Func<Scope>> _unreadHeads = new(ReferenceEqualityComparer.Instance);

    /// <summary>The scope of each impl whose head is read, which holds its type parameters for its methods.</summary>
    private readonly Dictionary<HirImpl, Scope> _heads = new(ReferenceEqualityComparer.Instance);

    /// <summary>The traits the guard of each type parameter names, which give it their fields as parts.</summary>
    private readonly Dictionary<TypeParameterSymbol, IReadOnlyList<TraitSymbol>> _guards = new(ReferenceEqualityComparer.Instance);

    /// <summary>The value parameter each guarded type parameter of a function holds for each field of its traits.</summary>
    private readonly Dictionary<(TypeParameterSymbol Guarded, TraitFieldSymbol Field), TypeParameterSymbol> _fields = [];

    /// <summary>The type parameters of functions, which hold a value parameter for each field of their traits.</summary>
    private readonly HashSet<TypeParameterSymbol> _holding = [];

    /// <summary>
    /// The state of the resolution of a project's program, with <paramref name="phase"/>, its own
    /// <paramref name="declarations"/> and <paramref name="refusals"/>, over what this one, the stdlib's, settled: each
    /// impl's head, each guard and each value parameter a guard holds, which the project's names read as they are.
    /// </summary>
    public ResolverState Extend(HirPhase phase, Declarations declarations, Refusals refusals)
    {
        var extended = new ResolverState(phase, declarations, refusals);
        foreach (var (impl, head) in _heads)
        {
            extended._heads.Add(impl, head);
        }

        foreach (var (parameter, traits) in _guards)
        {
            extended._guards.Add(parameter, traits);
        }

        foreach (var (key, field) in _fields)
        {
            extended._fields.Add(key, field);
        }

        extended._holding.UnionWith(_holding);
        return extended;
    }

    /// <summary>What this resolution wrote into <paramref name="slot"/>, read back before it seals.</summary>
    public T Read<T>(Slot<T> slot) => slot.Written(phase);

    /// <summary>Whether this resolution wrote <paramref name="slot"/> already.</summary>
    public bool Wrote<T>(Slot<T> slot) => slot.Holds(phase);

    /// <summary>
    /// <paramref name="name"/>, which the scope binds nothing, left open as the marked literal it reads as, `EUR23`; null
    /// where it is no word glued to an integer body.
    /// </summary>
    public OpenLiteralSymbol? Open(HirName name)
    {
        var built = phase.Program.Phase(HirPass.Build) ?? throw new InvalidOperationException("a name is resolved before its program is built");
        if (HirMarked.Of(name, built) is not { } literal)
        {
            return null;
        }

        return new OpenLiteralSymbol(literal);
    }

    /// <summary>Notes <paramref name="read"/>, how the file that declares <paramref name="alias"/> reads its target, which <see cref="Target"/> runs once.</summary>
    public void Declare(HirAlias alias, Action read) => _unread.Add(alias, read);

    /// <summary>
    /// The type the target of <paramref name="alias"/> names, read where the alias is declared, once, by whichever comes
    /// first: the alias's own item, or a path that names a variant through the alias, which may be read before it. Null
    /// when the target is no named type, and while it is being read: an alias whose target reaches it again.
    /// </summary>
    public Symbol? Target(HirAlias alias)
    {
        if (_unread.Remove(alias, out var read))
        {
            read();
        }

        if (alias.Target is not HirNamedType named || !named.Symbol.Holds(phase))
        {
            return null;
        }

        return named.Symbol.Written(phase);
    }

    /// <summary>Notes <paramref name="read"/>, how the file that declares <paramref name="impl"/> reads its head, which <see cref="Head"/> runs once.</summary>
    public void Declare(HirImpl impl, Func<Scope> read) => _unreadHeads.Add(impl, read);

    /// <summary>
    /// Reads the head of <paramref name="impl"/> where it is declared, once, by whichever comes first: the impl's own item,
    /// or a part that asks which traits a type implements. Whether the head is read: not while it is being read, by a
    /// part its own head writes.
    /// </summary>
    public bool ReadHead(HirImpl impl)
    {
        if (_unreadHeads.Remove(impl, out var read))
        {
            _heads[impl] = read();
        }

        return _heads.ContainsKey(impl);
    }

    /// <summary>The scope of <paramref name="impl"/>, which holds its type parameters for its methods, its head read.</summary>
    public Scope Head(HirImpl impl)
    {
        ReadHead(impl);
        return _heads[impl];
    }

    /// <summary>Notes <paramref name="traits"/>, the traits the guard of <paramref name="parameter"/> names.</summary>
    public void Guard(TypeParameterSymbol parameter, IReadOnlyList<TraitSymbol> traits) => _guards[parameter] = traits;

    /// <summary>
    /// The value parameter <paramref name="guarded"/>, a type parameter of a function a trait guards, holds for
    /// <paramref name="field"/>, a field of that trait, as `bar` of `Foo` for `C` of `where C is Foo`: declared once, by
    /// <paramref name="name"/>, the first name a parameter's type binds it to, as `b` of `C&lt;bar: b&gt;`, or the
    /// field's own where none does. Each call pins it to the value the impl at the type it passes fixes.
    /// </summary>
    public TypeParameterSymbol Field(TypeParameterSymbol guarded, TraitFieldSymbol field, HirSpan at, Token name)
    {
        if (_fields.TryGetValue((guarded, field), out var held))
        {
            return held;
        }

        var parameter = new HirTypeParameter(at, name, type: null) { Binds = field.Field, FieldOf = (HirTypeParameter)guarded.Declaration };
        held = new TypeParameterSymbol(parameter, name);
        Write(parameter.Symbol, held);
        _fields[(guarded, field)] = held;
        return held;
    }

    /// <summary>Whether <paramref name="guarded"/> holds value parameters for the fields of its traits: a function's type parameter does, an impl's not yet.</summary>
    public bool Holds(TypeParameterSymbol guarded) => _holding.Contains(guarded);

    /// <summary>Notes that <paramref name="guarded"/>, a type parameter of a function, holds a value parameter for each field of its traits.</summary>
    public void Hold(TypeParameterSymbol guarded) => _holding.Add(guarded);

    /// <summary>The traits the guard of <paramref name="parameter"/> names; none when it is unguarded.</summary>
    public IReadOnlyList<TraitSymbol> Traits(TypeParameterSymbol parameter) => _guards.GetValueOrDefault(parameter) ?? [];

    /// <summary>
    /// The one symbol of <paramref name="parameter"/>, which its declaration holds: made and written by whichever comes
    /// first, its declaration or a part a type argument names it by, which may be read before the item that declares it.
    /// </summary>
    public Symbol TypeParameter(HirTypeParameter parameter)
    {
        if (parameter.Symbol.Holds(phase))
        {
            return parameter.Symbol.Written(phase);
        }

        return Write(parameter.Symbol, new TypeParameterSymbol(parameter, parameter.Name));
    }

    /// <summary>
    /// Declares each of <paramref name="parameters"/> by <paramref name="declare"/>, which answers its symbol, and binds it
    /// in <paramref name="scope"/> by its name, the first of a name alone: a type parameter as a type, any other as a
    /// value. <paramref name="refuse"/> refuses each later one, which declares its own symbol, which no name reaches.
    /// </summary>
    public void BindOnce<TParameter>(IEnumerable<TParameter> parameters, Scope scope, Func<TParameter, Symbol> declare, Action<TParameter> refuse)
        where TParameter : HirParameter
    {
        var declared = new HashSet<string>(StringComparer.Ordinal);
        foreach (var parameter in parameters)
        {
            var symbol = declare(parameter);
            if (declared.Add(parameter.Name.Text))
            {
                Bind(scope, parameter.Span, parameter.Name, symbol);
            }
            else
            {
                refuse(parameter);
            }
        }
    }

    /// <summary>
    /// Binds <paramref name="name"/>, written at <paramref name="at"/>, to <paramref name="symbol"/> in
    /// <paramref name="scope"/>: the one place a name is declared in a body or a signature, so the one place nothing
    /// shadows. A name the program already gives a meaning is refused: a module, a type, a trait or an effect, a
    /// function or a constant of the module, a parameter, a local, or a type parameter in scope, and a neighbour the
    /// code's folder reaches by its short name. A name of the type
    /// namespace is seen from its own side alone: a type parameter of a stdlib generic gives a project type no second
    /// meaning, and a stdlib unit does not see the project's types. The name binds all the same, so its reads do not
    /// refuse again. `_` binds nothing a read reaches.
    /// </summary>
    public void Bind(Scope scope, HirSpan at, Token name, Symbol symbol)
    {
        if (!name.Is(Syntax.Discard) && Earlier(scope, name.Text) is { } earlier)
        {
            Refusals.Shadows(at, name, earlier);
        }

        scope.Bind(name.Text, symbol);
    }

    /// <summary>The declaration that already gives <paramref name="name"/> a meaning where it is bound in <paramref name="scope"/>, or null.</summary>
    private Symbol? Earlier(Scope scope, string name)
    {
        return scope.Value(name) ?? scope.Type(name) ?? Declarations.Named(name, scope.Side) ?? Declarations.Modules(scope.Side).Neighbour(scope.Folders, name);
    }

    /// <summary>
    /// <paramref name="item"/>, which <paramref name="name"/>, written in <paramref name="reader"/> at
    /// <paramref name="at"/>, names, bare or through a path, when the reader reaches it, as <see cref="Reaches"/> says;
    /// else refused, as a module's own item from another module, or as a private item a header names.
    /// </summary>
    public Symbol Reach(HirFile reader, HirSpan at, Token name, Symbol item)
    {
        if (Reaches(reader, item))
        {
            return item;
        }

        var module = Declarations.OwnerOf(item)!.Value.Module;
        var path = $"{module}::{Member(item, name)}";
        if (reader.Header)
        {
            return Refusals.Refuse(at, name,
                $"the header of `{Module(reader)}` names `{path}`, which is not in the header of `{module}`",
                $"A header names only what headers declare: declare `{name.Text}` in the header of `mod {module}`, or keep what names it out of the header.",
                ErrorCodes.PrivateInHeader);
        }

        return Refusals.Refuse(at, name, $"`{path}` is not in the header of `{module}`, so only `{module}` reaches it",
            $"Declare `{name.Text}` in the header of `mod {module}`, a `.ckh` file, to make it public, or reach it from inside `{module}`.",
            ErrorCodes.NotPublic);
    }

    /// <summary>How <paramref name="item"/>, named <paramref name="name"/>, is written after its module: a variant through its data type.</summary>
    private static string Member(Symbol item, Token name)
    {
        if (item is VariantSymbol variant)
        {
            return $"{variant.Data.Head.Name.Text}::{name.Text}";
        }

        return name.Text;
    }

    /// <summary>
    /// Whether <paramref name="reader"/> reaches <paramref name="item"/>: anything that is no module's item, as a
    /// local, a type parameter or a refusal; a stdlib item, which every program reaches; anything from the roster the
    /// compiler makes, which names every actor the config lists; an item a header declares, its module's public
    /// surface; and from a `.ck` file, any item of its own module. A header, being that surface, reaches only what is
    /// public. A stdlib unit has no header and names no project module, so the surface binds only the project's files.
    /// </summary>
    public bool Reaches(HirFile reader, Symbol item)
    {
        if (Declarations.OwnerOf(item) is not { } owner)
        {
            return true;
        }

        if (owner.Side == HirSide.Stdlib || reader.Side == HirSide.Stdlib)
        {
            return true;
        }

        if (reader.Roster)
        {
            return true;
        }

        if (Declarations.IsPublic(item))
        {
            return true;
        }

        if (reader.Header)
        {
            return false;
        }

        return Module(reader) == owner.Module;
    }

    /// <summary>The full name of the module of <paramref name="file"/>, as `Game::Net::Socket`.</summary>
    public string Module(HirFile file) => Read(file.Module.Declares).Name;

    /// <summary>Each of <paramref name="candidates"/>, the items a name may be, that <paramref name="reader"/> reaches.</summary>
    public IReadOnlyList<T> Reachable<T>(HirFile reader, IEnumerable<T> candidates)
        where T : Symbol => [.. candidates.Where(candidate => Reaches(reader, candidate))];

    /// <summary>Writes <paramref name="symbol"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T symbol)
    {
        slot.Write(phase, symbol);
        return symbol;
    }
}
