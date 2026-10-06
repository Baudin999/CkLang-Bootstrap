using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>An item of a comma-separated list, which holds the comma after it when one follows.</summary>
public interface ISeparated
{
    Token? Comma { get; }
}
