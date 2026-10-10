using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The names every file of a compile sees, read from every item before any name is resolved, so a name may refer to
/// an item declared after it: the types and the traits of the stdlib and the project, every variant by its name, the
/// modules of each side, the project's effects, and the operators Operators.ck declares. A table that holds a name
/// twice refuses it where the checker does today, and the first declaration stays.
/// </summary>
public sealed class Declarations : IHirItemVisitor<bool>
{
    private readonly Dictionary<string, List<Symbol>> _types = new(StringComparer.Ordinal);
    private readonly Dictionary<string, TraitSymbol> _traits = new(StringComparer.Ordinal);
    private readonly Dictionary<string, List<VariantSymbol>> _variants = new(StringComparer.Ordinal);
    private readonly Dictionary<string, EffectSymbol> _effects = new(StringComparer.Ordinal);
    private readonly Dictionary<(string Glyph, bool Infix), OperatorSymbol> _operators = [];
    private readonly Dictionary<HirNode, Symbol> _declared = new(ReferenceEqualityComparer.Instance);

    /// <summary>The names of the leaves, aliases and newtypes the stdlib declares, which no program type may take.</summary>
    private readonly HashSet<string> _stdlibTypes = new(StringComparer.Ordinal);
    private readonly Refusals _refusals;
    private bool _stdlib;

    private Declarations(HirProgram program, Refusals refusals)
    {
        _refusals = refusals;
        Stdlib = new ModuleTable(program.Stdlib, refusals: null);
        Project = new ModuleTable(program.Files, refusals);
        foreach (var file in program.Stdlib.Concat(program.Files))
        {
            _stdlib = file.Side == HirSide.Stdlib;
            foreach (var item in file.Items)
            {
                item.Accept(this);
            }
        }

        RequireOnce(program);
    }

    /// <summary>The modules of the stdlib, which a stdlib unit's paths name.</summary>
    public ModuleTable Stdlib { get; }

    /// <summary>The modules of the project, which a project file's paths name.</summary>
    public ModuleTable Project { get; }

    /// <summary>The modules a file of <paramref name="side"/> names by its paths: the stdlib's or the project's.</summary>
    public ModuleTable Modules(HirSide side) => side == HirSide.Stdlib ? Stdlib : Project;

    public static Declarations Of(HirProgram program, Refusals refusals) => new(program, refusals);

    /// <summary>The symbol the resolver gave the declaration <paramref name="node"/>, a type, a trait, a variant or an effect.</summary>
    public T Of<T>(HirNode node)
        where T : Symbol => (T)_declared[node];

    /// <summary>Every type of this name, a record, a data type, a leaf, an alias or a newtype: two only where the stdlib names a newtype's default alike.</summary>
    public IReadOnlyList<Symbol> Types(string name) => _types.GetValueOrDefault(name) ?? [];

    public TraitSymbol? Trait(string name) => _traits.GetValueOrDefault(name);

    /// <summary>Every variant of this name, of any data type.</summary>
    public IReadOnlyList<VariantSymbol> Variants(string name) => _variants.GetValueOrDefault(name) ?? [];

    public EffectSymbol? Effect(string name) => _effects.GetValueOrDefault(name);

    /// <summary>The operator of this glyph, infix or prefix, that Operators.ck declares.</summary>
    public OperatorSymbol Operator(IEnumerable<Token> glyph, bool infix)
    {
        var text = string.Concat(glyph.Select(token => token.Text));
        return _operators.GetValueOrDefault((text, infix))
            ?? throw new InvalidOperationException($"the operator `{text}` reached the HIR, though Operators.ck declares no such operator to parse it by");
    }

    public bool VisitFn(HirFn fn) => true;

    public bool VisitConst(HirConst constant) => true;

    public bool VisitRecordDecl(HirRecordDecl record) => Type(record, new RecordSymbol(record));

    public bool VisitData(HirData data)
    {
        Type(data, new DataSymbol(data));
        foreach (var variant in data.Variants)
        {
            var symbol = new VariantSymbol(data, variant);
            _declared[variant] = symbol;
            (_variants.TryGetValue(variant.Head.Name.Text, out var named) ? named : _variants[variant.Head.Name.Text] = []).Add(symbol);
        }

        return true;
    }

    public bool VisitEffect(HirEffect effect)
    {
        var symbol = new EffectSymbol(effect);
        _declared[effect] = symbol;
        if (!_stdlib && !_effects.TryAdd(effect.Name.Text, symbol))
        {
            _refusals.Refuse(effect.Span, effect.Name, $"the effect `{effect.Name.Text}` is declared twice", "Declare each effect once.");
        }

        return true;
    }

    public bool VisitTrait(HirTrait trait)
    {
        var symbol = new TraitSymbol(trait);
        _declared[trait] = symbol;
        if (!_traits.TryAdd(trait.Head.Name.Text, symbol))
        {
            _refusals.Refuse(trait.Span, trait.Head.Name, $"the trait `{trait.Head.Name.Text}` is already declared", "Give the trait its own name.");
        }

        return true;
    }

    public bool VisitImpl(HirImpl impl) => true;

    public bool VisitLeaf(HirLeaf leaf) => Type(leaf, new LeafSymbol(leaf)) && Stdlibs(leaf.Name);

    public bool VisitAlias(HirAlias alias) => Type(alias, new AliasSymbol(alias)) && Stdlibs(alias.Name);

    public bool VisitNewtype(HirNewtype newtype) => Type(newtype, new NewtypeSymbol(newtype)) && Stdlibs(newtype.Head.Name);

    public bool VisitOperator(HirOperatorDecl declaration)
    {
        var symbol = new OperatorSymbol(declaration);
        _declared[declaration] = symbol;
        if (_stdlib)
        {
            _operators.TryAdd((string.Concat(declaration.Glyph.Select(token => token.Text)), declaration.Fixity.Is(Syntax.Infix)), symbol);
        }

        return true;
    }

    /// <summary>Notes <paramref name="name"/> among the stdlib's leaves, aliases and newtypes when a stdlib unit declares it.</summary>
    private bool Stdlibs(Token name)
    {
        if (_stdlib)
        {
            _stdlibTypes.Add(name.Text);
        }

        return true;
    }

    private bool Type(HirItem declaration, Symbol symbol)
    {
        _declared[declaration] = symbol;
        var name = SymbolNames.Of(symbol)!.Value.Name.Text;
        (_types.TryGetValue(name, out var named) ? named : _types[name] = []).Add(symbol);
        return true;
    }

    /// <summary>
    /// Refuses a type the program declares that the stdlib declares as a leaf, an alias or a newtype, and a record or a
    /// data type declared twice, in the order the checker reads them: the program's records, then every data type
    /// without type parameters, then every generic one, the stdlib's first. Then a variant or a field declared twice.
    /// </summary>
    private void RequireOnce(HirProgram program)
    {
        var data = program.Stdlib.Concat(program.Files).SelectMany(file => file.Items).OfType<HirData>().ToList();
        IEnumerable<(HirItem Item, HirTypeHead Head)> declared = [
            .. program.Files.SelectMany(file => file.Items).OfType<HirRecordDecl>().Select(record => ((HirItem)record, record.Head)),
            .. data.Where(union => union.Head.Generics is null).Select(union => ((HirItem)union, union.Head)),
            .. data.Where(union => union.Head.Generics is not null).Select(union => ((HirItem)union, union.Head))];
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var (item, head) in declared)
        {
            var name = head.Name;
            if (_stdlibTypes.Contains(name.Text))
            {
                _refusals.Refuse(item.Span, name, $"`{name.Text}` is already a type the stdlib declares", "Give the type its own name.");
            }
            else if (!seen.Add(name.Text))
            {
                Twice(item.Span, name, $"the type `{name.Text}` is declared twice", "type");
            }
        }

        foreach (var union in data)
        {
            foreach (var variant in union.Variants.Where((variant, index) => union.Variants.Take(index).Any(earlier => earlier.Head.Name.Text == variant.Head.Name.Text)))
            {
                Twice(variant.Span, variant.Head.Name, $"`{union.Head.Name.Text}` declares the variant `{variant.Head.Name.Text}` twice", "variant");
            }
        }

        foreach (var record in program.Stdlib.Concat(program.Files).SelectMany(file => file.Items)
                     .SelectMany(item => item is HirData union ? union.Variants : item is HirRecordDecl record ? [record] : []))
        {
            var fields = record.Fields?.Parameters ?? [];
            foreach (var field in fields.Where((field, index) => fields.Take(index).Any(earlier => earlier.Name.Text == field.Name.Text)))
            {
                Twice(field.Span, field.Name, $"`{record.Head.Name.Text}` declares the field `{field.Name.Text}` twice", "field");
            }
        }
    }

    private void Twice(HirSpan at, Token name, string message, string kind) =>
        _refusals.Refuse(at, name, message, $"Give each {kind} its own name.", ErrorCodes.Duplicate);
}
