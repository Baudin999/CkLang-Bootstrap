using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// What an arm matches: an integer, `0`; a variant with its values, `Some(v)`, or its fields bound by name,
/// `Some { a, b }`, the variant named bare or by its path, as `Shape::Circle { r }`; a variant by its path alone,
/// `Option&lt;Int&gt;::None`; a bare name, `None`, which names a variant of the subject's data type; or a binding with
/// its type, `n: Shape`, which binds the whole value, or `sq: Square`, which binds the variant it names. `_` binds a
/// value no code reads. On a type parameter guarded by traits, a bare name may join more names, each after its type
/// word, as `Area and Sides`.
/// </summary>
public sealed class MatchPattern(SourceText file, IntegerExpression? literal, IReadOnlyList<PathSegment>? path,
    ParameterList? values, Parameter? bare, IReadOnlyList<(Token Joiner, Token Name)>? joined = null) : Node(file)
{
    public IntegerExpression? Literal { get; } = literal;

    /// <summary>The variant a pattern names other than bare, as `Some` in `Some(v)` or `Shape::Circle`; null for any other pattern.</summary>
    public IReadOnlyList<PathSegment>? Path { get; } = path;

    /// <summary>`(v)`, the one value of a variant written `Some&lt;T&gt;`, or `{ a, b }`, fields bound by their names.</summary>
    public ParameterList? Values { get; } = values;

    /// <summary>A bare name, as `None` or `_`, or a binding with its type, as `n: Shape` or `sq: Square`.</summary>
    public Parameter? Bare { get; } = bare;

    /// <summary>Each name after the bare one, with the type word, `and` or `or`, before it, as `and Sides` in `Area and Sides`.</summary>
    public IReadOnlyList<(Token Joiner, Token Name)> Joined { get; } = joined ?? [];

    /// <summary>The name of the variant this pattern names, if it names one: the last name of its path, or its bare name.</summary>
    public Token? Name => Path?[^1].Name ?? Bare?.Name;

    /// <summary>The name it binds the matched value to: `n` of `n: Shape`, `sq` of `sq: Square`, or `_`; null for a variant.</summary>
    public Parameter? Binding => Bare is { Type: not null } or { Discarded: true } ? Bare : null;

    /// <summary>Whether its values are written `(v)`, the one value of a variant written `Some&lt;T&gt;`.</summary>
    public bool Shorthand => Values?.Open.Is(Syntax.OpenParen) == true;

    public override IEnumerable<object?> Parts() => [Literal, .. Path ?? [], Values, Bare, .. Joined.SelectMany(name => new object?[] { name.Joiner, name.Name })];
}
