using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The names every file of a compile sees, read from every item before any name is resolved, so a name may refer to
/// an item declared after it: the types and the traits of the stdlib and the project, every variant by its name, the
/// modules of each side, the project's effects, and the operators Operators.ck declares, and by its name each field and
/// each method a trait declares, which an open symbol lists. Each declaration's symbol is made once, here, and written
/// into the node that declares it; every name that refers to it points at that same symbol. A table that holds a name
/// twice refuses the second where the checker does today: the first stays, and the second declares its own symbol, which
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

    /// <summary>The names of the leaves, aliases and newtypes the stdlib declares, which no program type may take.</summary>
    private readonly HashSet<string> _stdlibTypes = new(StringComparer.Ordinal);
    /// <summary>The first declaration of each name a type, a trait or an effect bears, and of each a function or a constant of any module bears, in source order.</summary>
    private readonly Dictionary<string, Symbol> _typeNamed = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Symbol> _valueNamed = new(StringComparer.Ordinal);
    private readonly HirPhase _phase;
    private readonly Refusals _refusals;
    private HirFile? _declaring;

    private Declarations(HirProgram program, HirPhase phase, Refusals refusals)
    {
        _phase = phase;
        _refusals = refusals;
        Stdlib = new ModuleTable(program.Stdlib, phase, refusals: null);
        Project = new ModuleTable(program.Files, phase, refusals);
        foreach (var file in program.Stdlib.Concat(program.Files))
        {
            _declaring = file;
            foreach (var item in file.Items)
            {
                item.Accept(this);
            }
        }

        RequireOnce(program);
    }

    /// <summary>The file whose items are being declared.</summary>
    private HirFile Declaring => _declaring ?? throw new InvalidOperationException("no file is being declared");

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

    /// <summary>Every type of this name, a record, a data type, a leaf, an alias or a newtype: two only where the stdlib names a newtype's default alike.</summary>
    public IReadOnlyList<Symbol> Types(string name) => _types.GetValueOrDefault(name) ?? [];

    /// <summary>The type, the trait or the effect that bears <paramref name="name"/> anywhere in the program, the stdlib included; null when none does.</summary>
    public Symbol? Named(string name) => _typeNamed.GetValueOrDefault(name);

    public TraitSymbol? Trait(string name) => _traits.GetValueOrDefault(name);

    /// <summary>Every variant of this name, of any data type.</summary>
    public IReadOnlyList<VariantSymbol> Variants(string name) => _variants.GetValueOrDefault(name) ?? [];

    /// <summary>Every field of this name, of any record or variant.</summary>
    public IReadOnlyList<FieldSymbol> Fields(string name) => _fields.GetValueOrDefault(name) ?? [];

    /// <summary>Every method of this name, of any trait.</summary>
    public IReadOnlyList<TraitMethodSymbol> Methods(string name) => _methods.GetValueOrDefault(name) ?? [];

    public EffectSymbol? Effect(string name) => _effects.GetValueOrDefault(name);

    /// <summary>The operator of this glyph, infix or prefix, that Operators.ck declares.</summary>
    public OperatorSymbol Operator(IEnumerable<Token> glyph, bool infix)
    {
        var text = string.Concat(glyph.Select(token => token.Text));
        return _operators.GetValueOrDefault((text, infix))
            ?? throw new InvalidOperationException($"the operator `{text}` reached the HIR, though Operators.ck declares no such operator to parse it by");
    }

    /// <summary>A function of a module, which its <see cref="ModuleTable"/> declares.</summary>
    public bool VisitFn(HirFn fn) => Claim(fn.Span, fn.Name, fn.Declares.Written(_phase), value: true);

    public bool VisitConst(HirConst constant) => Claim(constant.Span, constant.Name, constant.Declares.Written(_phase), value: true);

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
        Claim(effect.Span, effect.Name, symbol, value: false);
        foreach (var operation in symbol.Operations)
        {
            Declare(operation.Operation.Declares, operation);
        }

        if (!InStdlib && !_effects.TryAdd(effect.Name.Text, symbol))
        {
            _refusals.Refuse(effect.Span, effect.Name, $"the effect `{effect.Name.Text}` is declared twice", "Declare each effect once.");
        }

        return true;
    }

    public bool VisitTrait(HirTrait trait)
    {
        var symbol = Declare(trait.Declares, new TraitSymbol(trait));
        Claim(trait.Span, trait.Head.Name, symbol, value: false);
        foreach (var method in symbol.Methods)
        {
            Declare(method.Method.Declares, method);
            Add(_methods, method.Method.Name.Text, method);
        }

        if (!_traits.TryAdd(trait.Head.Name.Text, symbol))
        {
            _refusals.Refuse(trait.Span, trait.Head.Name, $"the trait `{trait.Head.Name.Text}` is already declared", "Give the trait its own name.");
        }

        return true;
    }

    public bool VisitImpl(HirImpl impl)
    {
        foreach (var method in impl.Methods)
        {
            Declare(method.Declares, new ImplMethodSymbol(impl, method));
        }

        return true;
    }

    public bool VisitLeaf(HirLeaf leaf) => Type(Declare(leaf.Declares, new LeafSymbol(leaf))) && Stdlibs(leaf.Name);

    public bool VisitAlias(HirAlias alias) => Type(Declare(alias.Declares, new AliasSymbol(alias))) && Stdlibs(alias.Name);

    public bool VisitDistinct(HirDistinct distinct) => Type(Declare(distinct.Declares, new DistinctSymbol(distinct))) && Stdlibs(distinct.Name);

    public bool VisitNewtype(HirNewtype newtype) => Type(Declare(newtype.Declares, new NewtypeSymbol(newtype))) && Stdlibs(newtype.Head.Name);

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
    /// Notes that <paramref name="symbol"/> bears <paramref name="name"/>, a value when a function or a constant, else a
    /// type, a trait or an effect. A type is named in the whole program and a value in its module and by its path, but no
    /// name is both: the later of the two declarations is refused, naming the earlier.
    /// </summary>
    private bool Claim(HirSpan at, Token name, Symbol symbol, bool value)
    {
        var (mine, other) = value ? (_valueNamed, _typeNamed) : (_typeNamed, _valueNamed);
        if (other.TryGetValue(name.Text, out var earlier))
        {
            _refusals.Shadows(at, name, earlier);
            return true;
        }

        mine.TryAdd(name.Text, symbol);
        return true;
    }

    private static void Add<T>(Dictionary<string, List<T>> table, string name, T symbol) =>
        (table.TryGetValue(name, out var named) ? named : table[name] = []).Add(symbol);

    /// <summary>Notes <paramref name="name"/> among the stdlib's leaves, aliases and newtypes when a stdlib unit declares it.</summary>
    private bool Stdlibs(Token name)
    {
        if (InStdlib)
        {
            _stdlibTypes.Add(name.Text);
        }

        return true;
    }

    private bool Type(Symbol symbol)
    {
        var declared = SymbolNames.Of(symbol)!.Value;
        var name = declared.Name.Text;
        Claim(declared.Node.Span, declared.Name, symbol, value: false);
        Add(_types, name, symbol);
        Modules(Declaring.Side).AddType(Declaring.Module.Name.Text, name, symbol);
        return true;
    }

    /// <summary>
    /// Refuses a type the program declares that the stdlib declares as a leaf, an alias or a newtype, and a type
    /// declared twice, in the order the checker reads them: the program's records, aliases and distinct types in source
    /// order, then every data type without type parameters, then every generic one, the stdlib's first. Then a variant
    /// or a field declared twice.
    /// </summary>
    private void RequireOnce(HirProgram program)
    {
        var data = program.Stdlib.Concat(program.Files).SelectMany(file => file.Items).OfType<HirData>().ToList();
        IEnumerable<(HirItem Item, Token Name)> declared = [
            .. program.Files.SelectMany(file => file.Items).SelectMany<HirItem, (HirItem, Token)>(item =>
                item is HirRecordDecl record ? [(record, record.Name)]
                : item is HirAlias alias ? [(alias, alias.Name)]
                : item is HirDistinct distinct ? [(distinct, distinct.Name)]
                : []),
            .. data.Where(union => union.Head.Generics is null).Select(union => ((HirItem)union, union.Head.Name)),
            .. data.Where(union => union.Head.Generics is not null).Select(union => ((HirItem)union, union.Head.Name))];
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var (item, name) in declared)
        {
            if (_stdlibTypes.Contains(name.Text))
            {
                _refusals.Refuse(item.Span, name, $"`{name.Text}` is already a type the stdlib declares", "Give the type its own name.");
            }
            else if (!seen.Add(name.Text))
            {
                Twice(item.Span, name, $"the type `{name.Text}` is declared twice", "type");
            }
        }

        foreach (var file in program.Stdlib.Concat(program.Files))
        {
            var modules = Modules(file.Side);
            foreach (var union in file.Items.OfType<HirData>().Where(union => modules.Module(union.Head.Name.Text) is not null))
            {
                _refusals.Refuse(union.Span, union.Head.Name,
                    $"`{union.Head.Name.Text}` names a module and a data type, so `{union.Head.Name.Text}::…` would read two ways",
                    "Give the module or the data type its own name.", ErrorCodes.Duplicate);
            }
        }

        foreach (var union in data)
        {
            foreach (var variant in union.Variants.Where((variant, index) => union.Variants.Take(index).Any(earlier => earlier.Head.Name.Text == variant.Head.Name.Text)))
            {
                Twice(variant.Span, variant.Head.Name, $"`{union.Head.Name.Text}` declares the variant `{variant.Head.Name.Text}` twice", "variant");
            }
        }

        foreach (var (record, named) in program.Stdlib.Concat(program.Files).SelectMany(file => file.Items)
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
}
