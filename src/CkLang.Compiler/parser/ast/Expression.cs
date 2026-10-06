using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>An expression: it has a value.</summary>
public abstract class Expression(SourceText file) : Node(file)
{
    public abstract T Accept<T>(IExpressionVisitor<T> visitor);
}
