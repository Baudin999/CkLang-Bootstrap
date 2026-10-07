namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// The methods for the literals: an integer, a string, a list, a record and a lambda, each written out in source, and
/// the true that stands for the missing filter of a comprehension, which no source spells.
/// </summary>
public interface ILiteralVisitor<out T>
{
    T VisitInteger(IntegerExpression literal);

    T VisitString(StringExpression literal);

    T VisitList(ListExpression list);

    T VisitRecord(RecordExpression record);

    T VisitTrue(TrueExpression truth);

    T VisitLambda(LambdaExpression lambda);
}
