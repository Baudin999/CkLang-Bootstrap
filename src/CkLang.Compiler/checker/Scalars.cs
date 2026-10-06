using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The types the stdlib declares and this compiler loads: every integer leaf of Floor.ckh and `Bool`, every alias,
/// and the newtypes String and List by name. A float leaf is declared but not loaded, since no float value lowers yet.
/// The compiler holds no list of its own.
/// </summary>
public sealed class Scalars
{
    /// <summary>The leaf attributes Floor.ckh declares: the width in bits, the signedness, and whether it is a float.</summary>
    private const string SizeAttribute = "size";
    private const string SignedAttribute = "signed";
    private const string FloatAttribute = "float";
    private const string True = "true";

    private readonly Dictionary<string, CkType> _leaves = new(StringComparer.Ordinal);
    private readonly Dictionary<string, AliasDecl> _aliases = new(StringComparer.Ordinal);
    private readonly Dictionary<string, NewtypeDecl> _newtypes = new(StringComparer.Ordinal);

    private Scalars(IReadOnlyList<StdlibUnit> units)
    {
        foreach (var leaf in units.SelectMany(unit => unit.All<LeafDecl>()))
        {
            if (Load(leaf) is { } type)
            {
                _leaves[leaf.Name.Text] = type;
            }
        }

        foreach (var alias in units.SelectMany(unit => unit.All<AliasDecl>()))
        {
            _aliases[alias.Name.Text] = alias;
        }

        foreach (var newtype in units.SelectMany(unit => unit.All<NewtypeDecl>()))
        {
            _newtypes[newtype.Name.Text] = newtype;
        }
    }

    public static Scalars Of(IReadOnlyList<StdlibUnit> units) => new(units);

    public CkType? Leaf(string name) => _leaves.GetValueOrDefault(name);

    public AliasDecl? Alias(string name) => _aliases.GetValueOrDefault(name);

    /// <summary>A non-leaf newtype the stdlib declares; for String and List, only its name and traits are read.</summary>
    public NewtypeDecl? Newtype(string name) => _newtypes.GetValueOrDefault(name);

    /// <summary>An integer leaf, `Bool`, or null for a float leaf.</summary>
    private static CkType? Load(LeafDecl leaf)
    {
        var bits = Attribute(leaf, SizeAttribute);
        if (Attribute(leaf, FloatAttribute).Text == True)
        {
            return null;
        }

        var width = int.TryParse(bits.Text, NumberStyles.None, CultureInfo.InvariantCulture, out var parsed) && parsed > 0
            ? parsed
            : throw new DiagnosticException(leaf.File, bits.Span, $"the leaf `{leaf.Name.Text}` has no positive size",
                "Declare its width in bits, as in `size: 8`.");
        return leaf.Name.Text == BoolType.BoolName
            ? new BoolType(width)
            : IntegerType.Of(leaf.Name.Text, width, Attribute(leaf, SignedAttribute).Text == True);
    }

    private static Token Attribute(LeafDecl leaf, string name) =>
        leaf.Attributes.GetValueOrDefault(name) ?? throw new DiagnosticException(leaf.File, leaf.Name.Span,
            $"the leaf `{leaf.Name.Text}` does not declare `{name}`", "A Floor leaf declares `size`, `signed` and `float`.");
}
