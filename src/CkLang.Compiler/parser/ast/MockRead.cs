using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>`StdioConsole::mock.lines`, a read of one field of the state of a module's mock.</summary>
public sealed class MockRead(SourceText file, Token module, Token separator, Token mock, Token dot, Token field) : Expression(file)
{
    public Token Module { get; } = module;

    public Token Separator { get; } = separator;

    public Token Mock { get; } = mock;

    public Token Dot { get; } = dot;

    public Token Field { get; } = field;

    public override IEnumerable<object?> Parts() => [Module, Separator, Mock, Dot, Field];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitMockRead(this);
}
