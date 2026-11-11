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
    /// <summary>The field written, before `:` or alone; null in parentheses, where a pattern stands for the variant's one value.</summary>
    public Token? Name { get; } = name;

    /// <summary>The `:` after the field; null for a field alone and for a value in parentheses.</summary>
    public Token? Colon { get; } = colon;

    /// <summary>Whether it is `a` alone, which binds the field by its name: the name stands with no colon.</summary>
    public bool Alone => Name is not null && Colon is null;

    /// <summary>The pattern the value or the field matches; for a field alone, `a`, its binding.</summary>
    public MatchPattern Pattern { get; } = pattern;

    public Token? Comma { get; } = comma;

    /// <summary>A field alone is written once, as its binding, which holds the name's token.</summary>
    public override IEnumerable<object?> Parts() => Alone ? [Pattern, Comma] : [Name, Colon, Pattern, Comma];
}
