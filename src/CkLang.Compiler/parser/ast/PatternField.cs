using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One entry of a <see cref="PatternList"/>, and the comma after it when one follows: in parentheses a pattern, as
/// `v` or `Circle { r }`; in braces a field and the pattern it matches, `a: p`, as a literal writes `a: value`, or the
/// field alone, `a`, which binds it by its name.
/// </summary>
public sealed class PatternField(SourceText file, Token? name, Token? colon, MatchPattern pattern, Token? comma) : Node(file), ISeparated
{
    /// <summary>The field written before `:`, or null where the pattern stands alone.</summary>
    public Token? Name { get; } = name;

    public Token? Colon { get; } = colon;

    /// <summary>The pattern the value or the field matches; for a field alone, `a`, its binding.</summary>
    public MatchPattern Pattern { get; } = pattern;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, Colon, Pattern, Comma];
}
