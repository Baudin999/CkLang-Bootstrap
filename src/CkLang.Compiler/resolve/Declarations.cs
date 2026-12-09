using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The names every file of a compile sees, read from every item before any name is resolved, so a name may refer to an
/// item declared after it: the types and the traits of the stdlib and the project, every variant by its name, the
/// modules of each side, the effects of both, and the operators Operators.ck declares, and by its name each field and
/// each method a trait declares, which an open symbol lists. Each declaration's symbol is made once, here, and written
/// into the node that declares it; every name that refers to it points at that same symbol. Each name a module, a type,
/// a trait, an effect or a type parameter bears is claimed once, program-wide, and a function or a constant once in its
/// module: the later declaration of a name is refused, the first stays, and the second declares its own symbol, which
/// no name reaches.
/// </summary>
public sealed class Declarations : IHirItemVisitor<bool>
{
    private readonly Dictionary<string, List<Symbol>> _types = new(StringComparer.Ordinal);
    private readonly Dictionary<string, TraitSymbol> _traits = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<VariantSymbol>> _variants = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<FieldSymbol>> _fields = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<TraitMethodSymbol>> _methods = new(StringComparer.Ordinal);
    private readonly Dictionary<string, EffectSymbol> _effects = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Glyph, bool Infix), OperatorSymbol> _operators = [];

    /// <summary>Every impl, with the side that declares it.</summary>
    private readonly List<(HirImpl Impl, HirSide Side)> _impls = [];

    /// <summary>The mock each module holds, by the module's name; a module holds one at most.</summary>
    private readonly Dictionary<string, HirMock> _mocks = new(StringComparer.Ordinal);

    /// <summary>
    /// The first declaration of each name the whole program names, in source order: a module, a type, a trait, an effect,
    /// and a function or a constant of any module. A later declaration of a name is refused, but for two values, which
    /// two modules may each declare and a module's own table refuses twice.
    /// </summary>
    private readonly Dictionary<string, Claimed> _claimed = new(StringComparer.Ordinal);

    /// <summary>The first function or constant of each name in each module, which that module's own scope reads bare.</summary>
    private readonly Dictionary<(string Module, string Name), Symbol> _moduleValues = [];

    /// <summary>The module, and its side, that declares each item of a module: a function, a constant, a type, a variant, a trait or an effect.</summary>
    private readonly Dictionary<Symbol, Owner> _owners = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each item a header declares, its module's public surface: in full, or a function by its signature.</summary>
    private readonly HashSet<Symbol> _public = new(ReferenceEqualityComparer.Instance);

    private readonly HirPhase _phase;
    private readonly Refusals _refusals;
    private HirFile? _declaring;

    /// <summary>The names of the stdlib's program, <paramref name="program"/>: its modules and every item its units declare.</summary>
    private Declarations(HirProgram program, HirPhase phase, Refusals refusals)
    {
        _phase = phase;
        _refusals = refusals;
        Stdlib = new ModuleTable(program.Units, phase, refusals);
        Project = new ModuleTable([], phase, refusals);
        foreach (var module in Stdlib.Roots)
        {
            Claim(module, HirSide.Stdlib);
        }

        Declare(program);
    }

    /// <summary>
    /// The names of <paramref name="program"/>, a project's: every name <paramref name="stdlib"/> holds, the stdlib's,
    /// each symbol its declaration holds, then the modules of the stdlib's units the project builds itself, its
    /// providers, the project's modules, and every item they declare.
    /// </summary>
    private Declarations(Declarations stdlib, HirProgram program, HirPhase phase, Refusals refusals)
    {
        _phase = phase;
        _refusals = refusals;
        Stdlib = stdlib.Stdlib.Extend(program.Units, phase, refusals);
        Project = new ModuleTable(program.Files, phase, refusals);
        Copy(stdlib._types, _types);
        Copy(stdlib._variants, _variants);
        Copy(stdlib._fields, _fields);
        Copy(stdlib._methods, _methods);
        _traits = new(stdlib._traits, StringComparer.Ordinal);
        _effects = new(stdlib._effects, StringComparer.Ordinal);
        _operators = new(stdlib._operators);
        _impls = [.. stdlib._impls];
        _mocks = new(stdlib._mocks, StringComparer.Ordinal);
        _claimed = new(stdlib._claimed, StringComparer.Ordinal);
        _moduleValues = new(stdlib._moduleValues);
        _owners = new(stdlib._owners, ReferenceEqualityComparer.Instance);
        _public = new(stdlib._public, ReferenceEqualityComparer.Instance);
        var held = stdlib.Stdlib.Roots.ToHashSet(ReferenceEqualityComparer.Instance);
        foreach (var unit in Stdlib.Roots.Where(root => !held.Contains(root)))
        {
            Claim(unit, HirSide.Stdlib);
        }

        foreach (var root in Project.Roots)
        {
            if (root is NamespaceSymbol space)
            {
                ClaimNamespace(space);
            }
            else
            {
                Claim(root, HirSide.Project);
            }
        }

        Declare(program);
        foreach (var folder in Project.FolderNames)
        {
            RequireNeighbours(folder);
        }
    }

    /// <summary>Declares every item of the trees <paramref name="program"/> holds itself, then refuses a variant or a field one declares twice.</summary>
    private void Declare(HirProgram program)
    {
        foreach (var file in program.Roots)
        {
            _declaring = file;
            foreach (var item in file.Items)
            {
                item.Accept(this);
            }
        }

        RequireOnce(program);
    }

    /// <summary>Copies each list of <paramref name="from"/> into <paramref name="into"/>, so what this table adds leaves the stdlib's as it is.</summary>
    private static void Copy<T>(Dictionary<string, List<T>> from, Dictionary<string, List<T>> into)
    {
        foreach (var (name, listed) in from)
        {
            into.Add(name, [.. listed]);
        }
    }

    /// <summary>The file whose items are being declared.</summary>
    private HirFile Declaring => _declaring ?? throw new InvalidOperationException("no file is being declared");

    /// <summary>The full name of the module of the file whose items are being declared.</summary>
    private string DeclaringModule => Declaring.Module.Declares.Written(_phase).Name;

    private bool InStdlib => Declaring.Side == HirSide.Stdlib;

    /// <summary>The modules of the stdlib, which a stdlib unit's paths name.</summary>
    public ModuleTable Stdlib { get; }

    /// <summary>The modules of the project, which a project file's paths name.</summary>
    public ModuleTable Project { get; }

    /// <summary>The modules a file of <paramref name="side"/> names by its paths: the stdlib's or the project's.</summary>
    public ModuleTable Modules(HirSide side) => side == HirSide.Stdlib ? Stdlib : Project;

    /// <summary>
    /// The names every file of <paramref name="program"/> sees, each declaration's symbol written into the node that
    /// declares it with <paramref name="phase"/>: an item, a variant, a field, a trait's method and an effect's
    /// operation. A table that holds a name twice refuses the second into <paramref name="refusals"/>.
    /// </summary>
    public static Declarations Of(HirProgram program, HirPhase phase, Refusals refusals) => new(program, phase, refusals);

    /// <summary>
    /// The names every file of <paramref name="program"/>, a project's, sees: those of <paramref name="stdlib"/>, the
    /// names of the stdlib it extends, and its own, each declaration's symbol written with <paramref name="phase"/>.
    /// </summary>
    public static Declarations Extend(Declarations stdlib, HirProgram program, HirPhase phase, Refusals refusals) => new(stdlib, program, phase, refusals);

    /// <summary>Every type of this name, a record, a data type, a leaf, an alias or a newtype: two only where the stdlib names a newtype's default alike.</summary>
    public IReadOnlyList<Symbol> Types(string name) => _types.GetValueOrDefault(name) ?? [];

    /// <summary>
    /// The module, type, trait or effect that bears <paramref name="name"/> where code of <paramref name="side"/> reads
    /// it, or null when none does: a stdlib unit sees the stdlib's names alone, a project file the stdlib's and its own.
    /// </summary>
    public Symbol? Named(string name, HirSide side)
    {
        if (!_claimed.TryGetValue(name, out var claimed))
        {
            return null;
        }

        if (IsValue(claimed.Symbol))
        {
            return null;
        }

        if (claimed.Side == HirSide.Project && side == HirSide.Stdlib)
        {
            return null;
        }

        return claimed.Symbol;
    }

    public TraitSymbol? Trait(string name) => _traits.GetValueOrDefault(name);

    /// <summary>Every variant of this name, of any data type.</summary>
    public IReadOnlyList<VariantSymbol> Variants(string name) => _variants.GetValueOrDefault(name) ?? [];

    /// <summary>Every variant, type and trait, by the name a case names it: what a misspelt case most likely meant is among them.</summary>
    public IEnumerable<(string Name, Symbol Case)> Cases()
    {
        foreach (var (name, variants) in _variants)
        {
            foreach (var variant in variants)
            {
                yield return (name, variant);
            }
        }

        foreach (var (name, types) in _types)
        {
            foreach (var type in types)
            {
                yield return (name, type);
            }
        }

        foreach (var (name, trait) in _traits)
        {
            yield return (name, trait);
        }
    }

    /// <summary>Every field of this name, of any record or variant.</summary>
    public IReadOnlyList<FieldSymbol> Fields(string name) => _fields.GetValueOrDefault(name) ?? [];

    /// <summary>Every method of this name, of any trait.</summary>
    public IReadOnlyList<TraitMethodSymbol> Methods(string name) => _methods.GetValueOrDefault(name) ?? [];

    public EffectSymbol? Effect(string name) => _effects.GetValueOrDefault(name);

    /// <summary>Every impl a file of <paramref name="side"/> sees: the stdlib's, and a project file the project's too.</summary>
    public IEnumerable<HirImpl> Impls(HirSide side) =>
        _impls.Where(each => side == HirSide.Project || each.Side == HirSide.Stdlib).Select(each => each.Impl);

    /// <summary>The mock the module <paramref name="module"/> holds, of the stdlib or the project, or null.</summary>
    public HirMock? Mock(string module) => _mocks.GetValueOrDefault(module);

    /// <summary>The module that declares <paramref name="item"/>, and its side, or null when it is no module's item.</summary>
    public Owner? OwnerOf(Symbol item) => _owners.TryGetValue(item, out var owner) ? owner : null;

    /// <summary>Whether a header declares <paramref name="item"/>, which makes it public.</summary>
    public bool IsPublic(Symbol item) => _public.Contains(item);

    /// <summary>The operator of this glyph, infix or prefix, that Operators.ck declares.</summary>
    public OperatorSymbol Operator(IEnumerable<Token> glyph, bool infix)
    {
        var text = string.Concat(glyph.Select(token => token.Text));
        return _operators.GetValueOrDefault((text, infix))
            ?? throw new InvalidOperationException($"the operator `{text}` reached the HIR, though Operators.ck declares no such operator to parse it by");
    }

    /// <summary>
    /// A function of a module, which its <see cref="ModuleTable"/> declares. A header's signature claims no name: the
    /// function its body gives claims it, and the signature makes it public.
    /// </summary>
    public bool VisitFn(HirFn fn)
    {
        var symbol = fn.Declares.Written(_phase);
        if (Declaring.Header)
        {
            _public.Add(symbol);
            return true;
        }

        Own(symbol);
        Claim(symbol, Declaring.Side);
        return true;
    }

    public bool VisitConst(HirConst constant)
    {
        var symbol = constant.Declares.Written(_phase);
        Own(symbol);
        Claim(symbol, Declaring.Side);
        return true;
    }

    public bool VisitRecordDecl(HirRecordDecl record)
    {
        var symbol = Declare(record.Declares, new RecordSymbol(record));
        Fields(symbol.Fields);
        return Type(symbol);
    }

    public bool VisitData(HirData data)
    {
        var symbol = Declare(data.Declares, new DataSymbol(data));
        foreach (var variant in symbol.Variants)
        {
            Declare(variant.Variant.Declares, variant);
            Own(variant);
            Add(_variants, variant.Variant.Head.Name.Text, variant);
            Fields(variant.Fields);
            foreach (var listed in variant.Variant.Head.Generics?.Parameters ?? [])
            {
                listed.Declares.Write(_phase, variant.Fields.FirstOrDefault(field => field.Declaration == listed));
            }
        }

        return Type(symbol);
    }

    public bool VisitEffect(HirEffect effect)
    {
        var symbol = Declare(effect.Declares, new EffectSymbol(effect));
        Own(symbol);
        Claim(symbol, Declaring.Side);
        foreach (var operation in symbol.Operations)
        {
            Declare(operation.Operation.Declares, operation);
        }

        _effects.TryAdd(effect.Name.Text, symbol);
        return true;
    }

    public bool VisitTrait(HirTrait trait)
    {
        var symbol = Declare(trait.Declares, new TraitSymbol(trait));
        Own(symbol);
        Claim(symbol, Declaring.Side);
        foreach (var field in symbol.Fields)
        {
            Declare(field.Field.Symbol, field);
        }

        foreach (var method in symbol.Methods)
        {
            Declare(method.Method.Declares, method);
            Add(_methods, method.Method.Name.Text, method);
        }

        _traits.TryAdd(trait.Head.Name.Text, symbol);

        return true;
    }

    /// <summary>The state of a type, an actor's: each field, which no scope binds outside the impls that name the state.</summary>
    public bool VisitState(HirState state)
    {
        foreach (var field in state.Fields)
        {
            Declare(field.Declares, new StateFieldSymbol(state, field));
        }

        return true;
    }

    public bool VisitImpl(HirImpl impl)
    {
        _impls.Add((impl, Declaring.Side));
        foreach (var method in impl.Methods)
        {
            Declare(method.Declares, new ImplMethodSymbol(impl, method));
        }

        return true;
    }

    /// <summary>
    /// A mock: each field of its state and each of its functions, which no scope binds outside the mock. A module holds
    /// one mock, as the HIR's build holds it. A header holds none, and the checker refuses one there, so it stands in for
    /// no operation.
    /// </summary>
    public bool VisitMock(HirMock mock)
    {
        foreach (var field in mock.State.Fields)
        {
            Declare(field.Declares, new StateFieldSymbol(mock.State, field));
        }

        foreach (var function in mock.Functions)
        {
            Declare(function.Declares, new MockFunctionSymbol(mock, function));
        }

        if (Declaring.Header)
        {
            return true;
        }

        var module = DeclaringModule;
        _mocks[module] = mock;

        return true;
    }

    /// <summary>The config file's value, which declares no name.</summary>
    public bool VisitConfig(HirConfig config) => true;

    public bool VisitLeaf(HirLeaf leaf) => Type(Declare(leaf.Declares, new LeafSymbol(leaf)));

    public bool VisitAlias(HirAlias alias) => Type(Declare(alias.Declares, new AliasSymbol(alias)));

    public bool VisitDistinct(HirDistinct distinct) => Type(Declare(distinct.Declares, new DistinctSymbol(distinct)));

    public bool VisitNewtype(HirNewtype newtype) => Type(Declare(newtype.Declares, new NewtypeSymbol(newtype)));

    public bool VisitOperator(HirOperatorDecl declaration)
    {
        var symbol = Declare(declaration.Declares, new OperatorSymbol(declaration));
        if (InStdlib)
        {
            _operators.TryAdd((string.Concat(declaration.Glyph.Select(token => token.Text)), declaration.Fixity.Is(Syntax.Infix)), symbol);
        }

        return true;
    }

    /// <summary>Writes <paramref name="symbol"/> into the slot of the node that declares it, and answers it.</summary>
    private T Declare<TSlot, T>(Slot<TSlot> slot, T symbol)
        where T : TSlot
    {
        slot.Write(_phase, symbol);
        return symbol;
    }

    /// <summary>
    /// Each of <paramref name="fields"/>, the fields of a record or a variant, written into the field that declares it,
    /// and found by its name. A variant's listed type parameter holds the field `value` it declares, or null.
    /// </summary>
    private void Fields(IReadOnlyList<FieldSymbol> fields)
    {
        foreach (var field in fields)
        {
            if (field.Declaration is HirFieldDecl declared)
            {
                Declare(declared.Symbol, field);
            }

            Add(_fields, field.Name, field);
        }
    }

    /// <summary>
    /// Notes that <paramref name="symbol"/>, declared on <paramref name="side"/>, bears its name, and refuses it, at its
    /// declaration, when an earlier one bears it too: nothing in CkLang shadows. A module, a type, a trait and an effect
    /// bear a name in the whole program. A function or a constant bears it in its own module, where a second is
    /// refused, and in the whole program against any other kind alone, since two modules may each declare a `double`.
    /// The stdlib's aliases of one name, `String` and `String<size>`, are one name by arity, so a stdlib alias after
    /// another is no second meaning.
    /// </summary>
    private void Claim(Symbol symbol, HirSide side)
    {
        var declared = SymbolNames.Of(symbol)!.Value;
        var name = declared.Name.Text;
        if (IsValue(symbol))
        {
            var key = (DeclaringModule, name);
            if (_moduleValues.TryGetValue(key, out var sibling))
            {
                _refusals.Shadows(declared.Node.Span, declared.Name, sibling);
                return;
            }

            _moduleValues.Add(key, symbol);
        }

        if (!_claimed.TryGetValue(name, out var earlier))
        {
            _claimed.Add(name, new Claimed(symbol, side));
            return;
        }

        if (IsValue(earlier.Symbol) && IsValue(symbol))
        {
            return;
        }

        if (symbol is AliasSymbol && earlier.Symbol is AliasSymbol && side == HirSide.Stdlib)
        {
            return;
        }

        _refusals.Shadows(declared.Node.Span, declared.Name, earlier.Symbol);
    }

    /// <summary>
    /// Notes that the module of the file being declared owns <paramref name="symbol"/>, an item of it, which a header
    /// declaring it makes public.
    /// </summary>
    private void Own(Symbol symbol)
    {
        _owners.Add(symbol, new Owner(DeclaringModule, Declaring.Side));
        if (Declaring.Header)
        {
            _public.Add(symbol);
        }
    }

    /// <summary>
    /// Notes that <paramref name="space"/>, a namespace at the root, bears its name in the whole program, as a module at
    /// the root does, and refuses it when an earlier declaration bears it: a project's folder shadows no stdlib module.
    /// </summary>
    private void ClaimNamespace(NamespaceSymbol space)
    {
        if (_claimed.TryGetValue(space.Name, out var earlier))
        {
            _refusals.Root(space, earlier.Symbol);
            return;
        }

        _claimed.Add(space.Name, new Claimed(space, HirSide.Project));
    }

    /// <summary>
    /// Refuses each name the code in <paramref name="folder"/>, a folder of the project, reaches a neighbour by, as
    /// <see cref="ModuleTable.First"/> finds it, when that name means something else too: a module, a namespace, a
    /// type, a trait or an effect the whole program sees, a neighbour of the same name, or a function or a constant of a
    /// module in the folder, whose own scope reads it bare. A name means one thing.
    /// </summary>
    private void RequireNeighbours(string folder)
    {
        var standing = Project.StandingIn(folder);
        var seen = new Dictionary<string, Symbol>(StringComparer.Ordinal);
        foreach (var (name, node) in Project.Neighbours(folder))
        {
            var earlier = seen.GetValueOrDefault(name) ?? Named(name, HirSide.Project);
            if (earlier is not null && earlier != node)
            {
                _refusals.Neighbour(node, name, folder, earlier);
            }

            seen.TryAdd(name, node);
            foreach (var module in standing)
            {
                if (_moduleValues.GetValueOrDefault((module, name)) is { } value)
                {
                    var declared = SymbolNames.Of(value)!.Value;
                    _refusals.Shadows(declared.Node.Span, declared.Name, node);
                }
            }
        }
    }

    /// <summary>Whether <paramref name="symbol"/> is a function or a constant, which a module names and its own scope reads bare, where a type is named in the whole program.</summary>
    private static bool IsValue(Symbol symbol) => symbol is FunctionSymbol or ConstSymbol;

    private static void Add<T>(Dictionary<string, List<T>> table, string name, T symbol) =>
        (table.TryGetValue(name, out var named) ? named : table[name] = []).Add(symbol);

    private bool Type(Symbol symbol)
    {
        var name = SymbolNames.Of(symbol)!.Value.Name.Text;
        Own(symbol);
        Claim(symbol, Declaring.Side);
        Add(_types, name, symbol);
        Modules(Declaring.Side).AddType(DeclaringModule, name, symbol);
        return true;
    }

    /// <summary>Refuses a variant or a field a data type or a record declares twice.</summary>
    private void RequireOnce(HirProgram program)
    {
        var data = program.Roots.SelectMany(file => file.Items).OfType<HirData>().ToList();
        foreach (var union in data)
        {
            foreach (var variant in union.Variants.Where((variant, index) => union.Variants.Take(index).Any(earlier => earlier.Head.Name.Text == variant.Head.Name.Text)))
            {
                Twice(variant.Span, variant.Head.Name, $"`{union.Head.Name.Text}` declares the variant `{variant.Head.Name.Text}` twice", "variant");
            }
        }

        foreach (var (record, named) in program.Roots.SelectMany(file => file.Items)
                     .SelectMany<HirItem, (IHirRecord Record, string Named)>(item => item is HirData union
                         ? union.Variants.Select(variant => ((IHirRecord)variant, $"{union.Head.Name.Text}::{variant.Name.Text}"))
                         : item is HirRecordDecl record ? [(record, record.Name.Text)] : []))
        {
            var fields = record.Fields?.Parameters ?? [];
            foreach (var field in fields.Where((field, index) => fields.Take(index).Any(earlier => earlier.Name.Text == field.Name.Text)))
            {
                Twice(field.Span, field.Name, $"`{named}` declares the field `{field.Name.Text}` twice", "field");
            }
        }
    }

    private void Twice(HirSpan at, Token name, string message, string kind) =>
        _refusals.Refuse(at, name, message, $"Give each {kind} its own name.", ErrorCodes.Duplicate);

    /// <summary>The first declaration of a name in the whole program, and the side of the compile that declares it.</summary>
    private readonly record struct Claimed(Symbol Symbol, HirSide Side);

    /// <summary>The module that declares an item, and the side of the compile it is on.</summary>
    public readonly record struct Owner(string Module, HirSide Side);
}
