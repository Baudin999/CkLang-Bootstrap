using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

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
    private const string True = "true";

    private readonly Dictionary<string, CkType> _leaves = new(StringComparer.Ordinal);
    private readonly HashSet<string> _unloaded = new(StringComparer.Ordinal);
    private readonly Dictionary<string, AliasDecl> _aliases = new(StringComparer.Ordinal);
    private readonly Dictionary<string, NewtypeDecl> _newtypes = new(StringComparer.Ordinal);

    private StdlibTypes(IReadOnlyList<SourceFile> units)
    {
        foreach (var leaf in units.SelectMany(unit => unit.Kinds.Leaves))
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

        foreach (var alias in units.SelectMany(unit => unit.Kinds.Aliases))
        {
            _aliases[alias.Name.Text] = alias;
        }

        foreach (var newtype in units.SelectMany(unit => unit.Kinds.Newtypes))
        {
            _newtypes[newtype.Name.Text] = newtype;
        }
    }

    public static StdlibTypes Of(IReadOnlyList<SourceFile> units) => new(units);

    /// <summary>Whether the stdlib declares a type of this name: a loaded leaf, an alias or a newtype.</summary>
    public bool Declares(string name) => _leaves.ContainsKey(name) || _aliases.ContainsKey(name) || _newtypes.ContainsKey(name);

    public CkType? Leaf(string name) => _leaves.GetValueOrDefault(name);

    /// <summary>Whether <paramref name="type"/> is a loaded Floor leaf, named as itself or by an alias.</summary>
    public bool IsLeaf(CkType type) => _leaves.ContainsValue(type);

    /// <summary>Whether this names a float leaf, which the stdlib declares and this compiler does not load.</summary>
    public bool Unloaded(string name) => _unloaded.Contains(name);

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

        var width = IntegerLiterals.TryReadSize(bits, out var parsed)
            ? parsed
            : throw new DiagnosticException(leaf.File, bits.Span, $"the leaf `{leaf.Name.Text}` has no positive size",
                "Declare its width in bits, as in `size: 8`.");
        return leaf.Name.Text == BoolType.BoolName
            ? new BoolType(width)
            : IntegerType.Of(leaf.Name.Text, width, Attribute(leaf, SignedAttribute).Text == True);
    }

    private static Token Attribute(LeafDecl leaf, string name) =>
        leaf.Attributes.Find(name)?.Word ?? throw new DiagnosticException(leaf.File, leaf.Name.Span,
            $"the leaf `{leaf.Name.Text}` does not declare `{name}`", "A Floor leaf declares `size`, `signed` and `float`.");
}
