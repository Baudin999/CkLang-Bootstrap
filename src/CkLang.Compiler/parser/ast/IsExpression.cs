using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `s is P`, `t is i32` or `s is not P`: a type test, which answers a Bool. The value on the left is tested against one
/// case its type has, named by <see cref="Pattern"/>: a variant of a data value, named bare or by its path, or a member
/// of a guarded type parameter. `not` negates the test.
/// </summary>
public sealed class IsExpression(SourceText file, Expression subject, Token isWord, Token? notWord, MatchPattern pattern)
    : Expression(file)
{
    public Expression Subject { get; } = subject;

    public Token IsWord { get; } = isWord;

    public Token? NotWord { get; } = notWord;

    /// <summary>The case tested, read as a match arm reads its variant or its member.</summary>
    public MatchPattern Pattern { get; } = pattern;

    /// <summary>Whether `not` negates the test, so it holds when the subject is not the case.</summary>
    public bool Negated => NotWord is not null;

    public override IEnumerable<object?> Parts() => [Subject, IsWord, NotWord, Pattern];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitIs(this);
}
