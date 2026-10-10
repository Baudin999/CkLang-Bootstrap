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

    private readonly Dictionary<string, CkType> _leaves = new(StringComparer.Ordinal);
    private readonly Dictionary<string, Token> _leafNames = new(StringComparer.Ordinal);
    private readonly HashSet<string> _unloaded = new(StringComparer.Ordinal);
    private readonly Dictionary<string, AliasDecl> _aliases = new(StringComparer.Ordinal);
    private readonly Dictionary<string, NewtypeDecl> _newtypes = new(StringComparer.Ordinal);

    private StdlibTypes(IReadOnlyList<SourceFile> units)
    {
        foreach (var leaf in units.SelectMany(unit => unit.Kinds.Leaves))
        {
            _leafNames[leaf.Name.Text] = leaf.Name;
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

    /// <summary>The name a leaf of this name is declared by, for the agreement leg alone; null when no leaf bears it.</summary>
    public Token? LeafName(string name) => _leafNames.GetValueOrDefault(name);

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
        if (Holds(leaf, FloatAttribute))
        {
            return null;
        }

        var size = Attribute(leaf, SizeAttribute);
        var width = size.Word is { } bits && IntegerLiterals.TryReadSize(bits, out var parsed)
            ? parsed
            : throw new DiagnosticException(leaf.File, size.Span, $"the leaf `{leaf.Name.Text}` has no positive size",
                "Declare its width in bits, as in `size: 8`.");
        var integer = IntegerType.Of(leaf.Name.Text, width, Holds(leaf, SignedAttribute));
        return leaf.Name.Text == BoolType.BoolName ? new BoolType(integer) : integer;
    }

    /// <summary>Whether the leaf sets the attribute to `true`.</summary>
    private static bool Holds(LeafDecl leaf, string name) => BoolExpression.Literal(Attribute(leaf, name).Value) is { Value: true };

    private static NamedValue Attribute(LeafDecl leaf, string name) =>
        leaf.Attributes.Find(name) ?? throw new DiagnosticException(leaf.File, leaf.Name.Span,
            $"the leaf `{leaf.Name.Text}` does not declare `{name}`", "A Floor leaf declares `size`, `signed` and `float`.");
}
