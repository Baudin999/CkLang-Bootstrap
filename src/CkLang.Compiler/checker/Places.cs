using CkLang.Compiler.Foundation;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>A place `with mut` writes: a name, a field of a place, or a slot of a place. Its root is a name.</summary>
public static class Places
{
    public static NameExpression Root(Expression place)
    {
        if (place is FieldExpression field)
        {
            return Root(field.Target);
        }

        if (place is IndexExpression index)
        {
            return Root(index.Target);
        }

        return place as NameExpression
            ?? throw new DiagnosticException(place.File, place.Span, "`with mut` writes into a place",
                "Write a name, a field or a list slot, as in `xs[i] with mut value;`.");
    }

    /// <summary>Whether two places the checker typed are one: the same declaration, and the same fields of it.</summary>
    public static bool Same(NodeTable<NameExpression, Node> names, Expression one, Expression other) =>
        one is NameExpression name && other is NameExpression same
            ? names.Of(name) == names.Of(same)
            : one is FieldExpression field && other is FieldExpression twin && field.Name.Text == twin.Name.Text
              && Same(names, field.Target, twin.Target);
}
