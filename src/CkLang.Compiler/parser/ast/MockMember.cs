using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// `StdioConsole::mock.lines`, a member of a module's mock as written: a field of its state, which a test reads, or,
/// as the callee of a call, `StdioConsole::mock.feed`, a function of it, which a test calls.
/// </summary>
public sealed class MockMember(SourceText file, Token module, Token separator, Token mock, Token dot, Token member) : Expression(file)
{
    public Token Module { get; } = module;

    public Token Separator { get; } = separator;

    public Token Mock { get; } = mock;

    public Token Dot { get; } = dot;

    public Token Member { get; } = member;

    public override object?[] Parts() => [Module, Separator, Mock, Dot, Member];

    public override T Accept<T>(IExpressionVisitor<T> visitor) => visitor.VisitMockMember(this);
}
