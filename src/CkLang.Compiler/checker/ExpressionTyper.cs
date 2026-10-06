using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>Types expressions against the bindings in scope. It stops at the first error.</summary>
public sealed class ExpressionTyper : IExpressionVisitor<CkType>
{
    private readonly Scopes<Binding> _scopes;

    public ExpressionTyper(Scopes<Binding> scopes)
    {
        _scopes = scopes;
    }

    /// <summary>Checks that an expression has the expected type. An empty list takes its type from here.</summary>
    public void Expect(Expression expression, CkType expected)
    {
        if (expression is ListExpression && expected.Name == CkType.ListName)
        {
            return;
        }

        var actual = expression.Accept(this);
        if (actual != expected)
        {
            throw new DiagnosticException(expression.File, expression.Span,
                $"this is {actual}, but {expected} is expected here",
                "Write a value of the expected type.");
        }
    }

    public CkType VisitName(NameExpression name) => Binding.Find(_scopes, name).Type;

    public CkType VisitInteger(IntegerExpression literal) =>
        IntegerLiterals.TryRead(literal.Literal, out _)
            ? CkType.Int
            : throw new DiagnosticException(literal.File, literal.Span,
                $"`{literal.Literal.Text}` does not fit in an Int",
                "An Int holds values from -9223372036854775808 to 9223372036854775807.");

    public CkType VisitString(StringExpression literal) => CkType.String;

    public CkType VisitList(ListExpression list) =>
        throw new DiagnosticException(list.File, list.Span, "a list literal needs a declared list type",
            "Bind it with a type, as in `const deps: List<String> = [];`.");

    public CkType VisitBinary(BinaryExpression binary)
    {
        Expect(binary.Left, CkType.Int);
        Expect(binary.Right, CkType.Int);
        return binary.Operator.Text == Syntax.Less ? CkType.Bool : CkType.Int;
    }
}
