using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// What an arm matches: an integer, `0`; a variant with its values, `Some(v)`, or its fields bound by name,
/// `Some { a, b }`, the variant named bare or by its path, as `Shape::Circle { r }`; a variant by its path alone,
/// `Option&lt;Int&gt;::None`; or a bare name, `None` or `n`, which names a variant of the subject's data type or else
/// binds the whole value. `_` binds a value no code reads.
/// </summary>
public sealed class MatchPattern(SourceText file, IntegerExpression? literal, IReadOnlyList<PathSegment>? path,
    ParameterList? values, Parameter? bare) : Node(file)
{
    public IntegerExpression? Literal { get; } = literal;

    /// <summary>The variant a pattern names other than bare, as `Some` in `Some(v)` or `Shape::Circle`; null for any other pattern.</summary>
    public IReadOnlyList<PathSegment>? Path { get; } = path;

    /// <summary>`(v)`, the one value of a variant written `Some&lt;T&gt;`, or `{ a, b }`, fields bound by their names.</summary>
    public ParameterList? Values { get; } = values;

    /// <summary>A bare name, as `None` or `n`: a variant when the subject's data type has one so named, else a binding.</summary>
    public Parameter? Bare { get; } = bare;

    /// <summary>The name of the variant this pattern names, if it names one: the last name of its path, or its bare name.</summary>
    public Token? Name => Path?[^1].Name ?? Bare?.Name;

    /// <summary>Whether its values are written `(v)`, the one value of a variant written `Some&lt;T&gt;`.</summary>
    public bool Shorthand => Values?.Open.Is(Syntax.OpenParen) == true;

    public override IEnumerable<object?> Parts() => [Literal, .. Path ?? [], Values, Bare];
}
