namespace CkLang.Compiler.Parser.Ast;

/// <summary>The methods for the literals, the values written out in source: an integer, a string, a list and a record.</summary>
public interface ILiteralVisitor<out T>
{
    T VisitInteger(IntegerExpression literal);

    T VisitString(StringExpression literal);

    T VisitList(ListExpression list);

    T VisitRecord(RecordExpression record);
}
