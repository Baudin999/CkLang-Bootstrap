using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The types the stdlib declares and this compiler loads: every integer leaf of Floor.ckh and `Bool`, every alias,
/// and the newtypes String and List by name. A float leaf is declared but not loaded, since no float value lowers yet.
/// The compiler holds no list of its own.
/// </summary>
public sealed class StdlibTypes
{
    /// <summary>The leaf attributes Floor.ckh declares: the width in bits, the signedness, and whether it is a float.</summary>
    private const string SizeAttribute = "size";
    private const string SignedAttribute = "signed";
    private const string FloatAttribute = "float";

    private readonly Dictionary<string, CkType> _leaves = new(StringComparer.Ordinal);
    private readonly HashSet<string> _unloaded = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirNewtype> _newtypes = new(StringComparer.Ordinal);
    private readonly Dictionary<string, HirAlias> _aliases = new(StringComparer.Ordinal);

    private StdlibTypes(IReadOnlyList<HirFile> units)
    {
        var items = units.SelectMany(unit => unit.Items).ToList();
        foreach (var leaf in items.OfType<HirLeaf>())
        {
            if (Load(leaf) is { } type)
            {
                _leaves[leaf.Name.Text] = type;
            }
            else
            {
                _unloaded.Add(leaf.Name.Text);
            }
        }

        foreach (var alias in items.OfType<HirAlias>())
        {
            _aliases[alias.Name.Text] = alias;
        }

        foreach (var newtype in items.OfType<HirNewtype>())
        {
            _newtypes[newtype.Head.Name.Text] = newtype;
        }
    }

    public static StdlibTypes Of(IReadOnlyList<HirFile> units) => new(units);

    public CkType? Leaf(string name) => _leaves.GetValueOrDefault(name);

    /// <summary>Whether <paramref name="type"/> is a loaded Floor leaf, named as itself or by an alias.</summary>
    public bool IsLeaf(CkType type) => _leaves.ContainsValue(type);

    /// <summary>Whether this names a float leaf, which the stdlib declares and this compiler does not load.</summary>
    public bool Unloaded(string name) => _unloaded.Contains(name);

    public HirAlias? Alias(string name) => _aliases.GetValueOrDefault(name);

    /// <summary>A non-leaf newtype the stdlib declares; for String and List, only its name and traits are read.</summary>
    public HirNewtype? Newtype(string name) => _newtypes.GetValueOrDefault(name);

    /// <summary>An integer leaf, `Bool`, or null for a float leaf.</summary>
    private static CkType? Load(HirLeaf leaf)
    {
        if (Holds(leaf, FloatAttribute))
        {
            return null;
        }

        var size = Attribute(leaf, SizeAttribute);
        var width = IntegerLiterals.TryReadSize(size.Literal, out var parsed)
            ? parsed
            : throw new DiagnosticException(leaf.Span.File, size.Literal.Span, $"the leaf `{leaf.Name.Text}` has no positive size",
                "Declare its width in bits, as in `size: 8`.");
        var integer = IntegerType.Of(leaf.Name.Text, width, Holds(leaf, SignedAttribute));
        return leaf.Name.Text == BoolType.BoolName ? new BoolType(integer) : integer;
    }

    /// <summary>Whether the leaf sets the attribute to `true`.</summary>
    private static bool Holds(HirLeaf leaf, string name) => Attribute(leaf, name).Literal.Is(Syntax.True);

    private static HirLeafAttribute Attribute(HirLeaf leaf, string name) =>
        leaf.Attributes.FirstOrDefault(attribute => attribute.Name.Text == name) ?? throw new DiagnosticException(leaf.Span.File, leaf.Name.Span,
            $"the leaf `{leaf.Name.Text}` does not declare `{name}`", "A Floor leaf declares `size`, `signed` and `float`.");
}
