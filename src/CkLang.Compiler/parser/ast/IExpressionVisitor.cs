namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One method per expression node, so a new node is a compile error in every pass until it handles it.
/// </summary>
public interface IExpressionVisitor<out T>
{
    T VisitInteger(IntegerExpression literal);

    T VisitMarked(MarkedExpression literal);

    T VisitFraction(FractionExpression literal);

    T VisitString(StringExpression literal);

    T VisitChar(CharExpression literal);

    T VisitList(ListExpression list);

    T VisitRecord(RecordExpression record);

    T VisitBool(BoolExpression literal);

    T VisitLambda(LambdaExpression lambda);

    T VisitIf(IfExpression conditional);

    T VisitMatch(MatchExpression match);

    T VisitName(NameExpression name);

    T VisitOperator(OperatorExpression application);

    T VisitIs(IsExpression test);

    T VisitParen(ParenExpression paren);

    T VisitCoercion(CoercionExpression coercion);

    T VisitPath(PathExpression path);

    T VisitCall(CallExpression call);

    T VisitField(FieldExpression field);

    T VisitMockMember(MockMember read);

    T VisitIndex(IndexExpression index);

    T VisitComprehension(ComprehensionExpression comprehension);

    T VisitAwait(AwaitExpression awaited);

    T VisitPipe(PipeExpression pipe);
}
