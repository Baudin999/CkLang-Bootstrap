namespace CkLang.Compiler.Parser.Ast;

/// <summary>One method per expression node, so a new node is a compile error in every pass until it handles it.</summary>
public interface IExpressionVisitor<out T>
{
    T VisitName(NameExpression name);

    T VisitInteger(IntegerExpression literal);

    T VisitString(StringExpression literal);

    T VisitList(ListExpression list);

    T VisitBinary(BinaryExpression binary);

    T VisitParen(ParenExpression paren);

    T VisitCoerce(CoerceExpression coerce);

    T VisitRecord(RecordExpression record);

    T VisitField(FieldExpression field);

    T VisitIndex(IndexExpression index);
}
