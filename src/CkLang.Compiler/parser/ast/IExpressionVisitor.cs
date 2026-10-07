namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One method per expression node, so a new node is a compile error in every pass until it handles it. The literals'
/// methods come from <see cref="ILiteralVisitor{T}"/>, and those of the expressions that choose a block from
/// <see cref="IBranchingVisitor{T}"/>.
/// </summary>
public interface IExpressionVisitor<out T> : ILiteralVisitor<T>, IBranchingVisitor<T>
{
    T VisitName(NameExpression name);

    T VisitBinary(BinaryExpression binary);

    T VisitParen(ParenExpression paren);

    T VisitCoercion(CoercionExpression coercion);

    T VisitPath(PathExpression path);

    T VisitCall(CallExpression call);

    T VisitField(FieldExpression field);

    T VisitIndex(IndexExpression index);

    T VisitComprehension(ComprehensionExpression comprehension);
}
