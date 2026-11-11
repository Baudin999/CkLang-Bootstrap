using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// What an arm matches: a literal, an integer, `0`, a char, `'a'`, or a truth, `true` or `false`; a variant with the
/// pattern of its value, `Some(p)`, or its fields matched by name, `Some { a, b: p }`, the variant named bare or by its
/// path, as `Shape::Circle { r }`; a variant by its path alone, `Option&lt;Int&gt;::None`; a bare name, `None`, which
/// atop an arm names a variant of the subject's data type and inside another pattern binds the value there, as `v` in
/// `Some(v)`; or a binding with its type, `n: Int`, which binds the whole value of an open type, or `sq: Square`, which
/// binds the variant it names. `_` binds a value no code reads. Patterns nest as construction nests values, as
/// `Some(Circle { r })`. On a type parameter guarded by traits, a bare name may join more names, each after its type
/// word, as `Area and Sides`.
/// </summary>
public sealed class MatchPattern(SourceText file, Expression? literal, IReadOnlyList<PathSegment>? path,
    PatternList? values, Parameter? bare, IReadOnlyList<JoinedName>? joined = null, bool binds = false) : Node(file)
{
    /// <summary>The literal it matches, an <see cref="IntegerExpression"/>, a <see cref="CharExpression"/> or a <see cref="BoolExpression"/>; null for any other pattern.</summary>
    public Expression? Literal { get; } = literal;

    /// <summary>The variant a pattern names other than bare, as `Some` in `Some(v)` or `Shape::Circle`; null for any other pattern.</summary>
    public IReadOnlyList<PathSegment>? Path { get; } = path;

    /// <summary>`(p)`, the pattern of the one value of a variant written `Some&lt;T&gt;`, or `{ a, b: p }`, fields matched by their names.</summary>
    public PatternList? Values { get; } = values;

    /// <summary>A bare name, as `None` or `_`, or a binding with its type, as `n: Int` or `sq: Square`.</summary>
    public Parameter? Bare { get; } = bare;

    /// <summary>Each name after the bare one, with the type word, `and` or `or`, before it, as `and Sides` in `Area and Sides`.</summary>
    public IReadOnlyList<JoinedName> Joined { get; } = joined ?? [];

    /// <summary>
    /// Whether the bare name binds the value where it stands: inside another pattern, as `v` in `Some(v)`, or with its
    /// type, as `n: Int`. Atop an arm a bare name without a type names a case, as `None`.
    /// </summary>
    public bool Binds { get; } = binds;

    public override IEnumerable<object?> Parts() => [Literal, .. Path ?? [], Values, Bare, .. Joined];
}
