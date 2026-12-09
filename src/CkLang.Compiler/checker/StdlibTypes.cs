using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The types the stdlib declares and this compiler loads: every integer leaf of Floor.ckh, `Bool`, `Unit`, every float
/// leaf, every alias without parameters, the newtype List by name, every newtype over a representation, as `Decimal`,
/// and every data type, as `Option`. The compiler holds no list of its own.
/// </summary>
public sealed class StdlibTypes
{
    /// <summary>The leaf attributes Floor.ckh declares: the width in bits, the signedness, and whether it is a float.</summary>
    private const string SizeAttribute = "size";
    private const string SignedAttribute = "signed";
    private const string FloatAttribute = "float";

    private readonly Dictionary<string, CkType> _leaves = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirNewtype> _newtypes = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirAlias> _aliases = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirDistinct> _distincts = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirData> _data = new(StringComparer.Ordinal);

    private readonly ErrorSink _sink;

    private StdlibTypes(IReadOnlyList<HirFile> units, ErrorSink sink)
    {
        _sink = sink;
        var items = units.SelectMany(unit => unit.Items).ToList();
        foreach (var leaf in items.OfType<HirLeaf>())
        {
            _leaves[leaf.Name.Text] = Load(leaf);
        }

        foreach (var alias in items.OfType<HirAlias>().Where(alias => alias.Head.Generics is null))
        {
            _aliases[alias.Name.Text] = alias;
        }

        foreach (var distinct in items.OfType<HirDistinct>())
        {
            _distincts[distinct.Name.Text] = distinct;
        }

        foreach (var data in items.OfType<HirData>())
        {
            _data[data.Head.Name.Text] = data;
        }

        foreach (var newtype in items.OfType<HirNewtype>())
        {
            _newtypes[newtype.Head.Name.Text] = newtype;
        }
    }

    /// <summary>The types the stdlib's <paramref name="units"/> declare, a refused leaf reported into <paramref name="sink"/>.</summary>
    public static StdlibTypes Of(IReadOnlyList<HirFile> units, ErrorSink sink) => new(units, sink);

    public CkType? Leaf(string name) => _leaves.GetValueOrDefault(name);

    /// <summary>Whether <paramref name="type"/> is a loaded Floor leaf, named as itself or by an alias.</summary>
    public bool IsLeaf(CkType type) => _leaves.ContainsValue(type);

    public HirAlias? Alias(string name) => _aliases.GetValueOrDefault(name);

    /// <summary>A newtype over a representation the stdlib declares, as `Decimal`, or null.</summary>
    public HirDistinct? Distinct(string name) => _distincts.GetValueOrDefault(name);

    /// <summary>A data type the stdlib declares, as `Option`, or null.</summary>
    public HirData? Data(string name) => _data.GetValueOrDefault(name);

    /// <summary>A non-leaf newtype the stdlib declares; for List, only its name and traits are read.</summary>
    public HirNewtype? Newtype(string name) => _newtypes.GetValueOrDefault(name);

    /// <summary>
    /// `Unit`, the leaf of `size: 0`, whose one value takes no bit, an integer leaf, `Bool`, `Char`, or a float leaf, which
    /// declares `float: true`: f32, IEEE 754's binary32, or f64, binary64, the formats every later phase reads a float
    /// in, so a float leaf of any other size is a defect of the stdlib this compiler is built with.
    /// </summary>
    private CkType Load(HirLeaf leaf)
    {
        var size = Attribute(leaf, SizeAttribute);
        if (IntegerLiterals.TryRead(size.Literal, out var bits) && bits == 0)
        {
            return UnitType.Instance;
        }

        var width = IntegerLiterals.TryReadWidth(size.Literal, out var parsed)
            ? parsed
            : throw Refuse.At(_sink, leaf.Span, size.Literal, $"the leaf `{leaf.Name.Text}` has no positive size",
                "Declare its width in bits, as in `size: 8`.", ErrorCodes.LeafAttribute);
        if (Holds(leaf, FloatAttribute))
        {
            return FloatFormat.Of(width) is { } format ? new FloatType(leaf.Name.Text, format)
                : throw new InvalidOperationException($"compiler bug: the stdlib declares the float leaf `{leaf.Name.Text}` of {width} bits, and every float is binary32 or binary64");
        }

        var integer = IntegerType.Of(leaf.Name.Text, width, Holds(leaf, SignedAttribute));
        if (leaf.Name.Text == LanguageNames.Bool)
        {
            return new BoolType(integer);
        }

        if (leaf.Name.Text == LanguageNames.Char)
        {
            return new CharType(integer);
        }

        return integer;
    }

    /// <summary>Whether the leaf sets the attribute to `true`.</summary>
    private bool Holds(HirLeaf leaf, string name) => Attribute(leaf, name).Literal.Is(Syntax.True);

    private HirLeafAttribute Attribute(HirLeaf leaf, string name) =>
        leaf.Attributes.FirstOrDefault(attribute => attribute.Name.Text == name) ?? throw Refuse.At(_sink, leaf.Span, leaf.Name,
            $"the leaf `{leaf.Name.Text}` does not declare `{name}`", "A Floor leaf declares `size`, `signed` and `float`.", ErrorCodes.LeafAttribute);
}
