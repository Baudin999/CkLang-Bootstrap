using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The two ways a value meets a type. <see cref="Expect"/> is an exact slot: a field, an operand, a `with mut`.
/// <see cref="Coerce"/> is a written target, `::` or an annotated `let`, which converts within a class. In both, a
/// string or list literal takes its bound from the slot, as long as its content fits.
/// </summary>
public sealed class Slots(ExpressionTyper typer)
{
    private const string OpenBoundedConversion =
        "Converting a bounded value into another bound is not settled for inline storage; it is an open question.";

    public void Expect(Expression expression, CkType expected)
    {
        if (FitsLiteral(expression, expected, written: false))
        {
            return;
        }

        var actual = expression.Accept(typer);
        if (actual != expected)
        {
            throw new DiagnosticException(expression.File, expression.Span,
                $"this is {actual}, but {expected} is expected here", "Write a value of the expected type.");
        }
    }

    public void Coerce(Expression expression, CkType target)
    {
        if (FitsLiteral(expression, target, written: true))
        {
            return;
        }

        var actual = expression.Accept(typer);
        if (actual == target)
        {
            return;
        }

        if (actual is IntegerType && target is IntegerType integer)
        {
            RequireHeld(expression, integer);
            return;
        }

        throw actual.GetType() == target.GetType() && actual is ListType
            ? new DiagnosticException(expression.File, expression.Span,
                $"this {actual} does not convert into {target} yet", OpenBoundedConversion)
            : new DiagnosticException(expression.File, expression.Span, ErrorCodes.Mismatch,
                $"this is {actual}, which does not convert into {target}",
                "A conversion stays within one class: integers, truth, text, lists, or one record.");
    }

    /// <summary>When the compiler knows the value, the target type must hold it.</summary>
    public void RequireHeld(Expression expression, IntegerType target)
    {
        if (expression.Accept(typer.Known) is { } value && !target.Holds(value))
        {
            throw new DiagnosticException(expression.File, expression.Span, ErrorCodes.KnownValueDoesNotFit,
                $"the value {value} does not fit `{target}`, which holds {target.Min} to {target.Max}; a value known at compile time is refused, never truncated",
                "Write a value the target type holds.");
        }
    }

    /// <summary>A literal fitted to its slot takes the slot's type, and so do the parentheses around it.</summary>
    private bool FitsLiteral(Expression expression, CkType slot, bool written)
    {
        if (!FitsUnwrapped(Unwrap(expression), slot, written))
        {
            return false;
        }

        for (var at = expression; at is ParenExpression paren; at = paren.Inner)
        {
            typer.Types.Note(at, slot);
        }

        typer.Types.Note(Unwrap(expression), slot);
        return true;
    }

    /// <summary>A string literal is a list literal written in quotes: its bytes are the elements of a list of byte.</summary>
    private bool FitsUnwrapped(Expression literal, CkType slot, bool written)
    {
        if (slot is not ListType list)
        {
            return false;
        }

        if (literal is StringExpression text && list.HoldsText)
        {
            Measure(literal, typer.Strings.Note(text, StringLiterals.Bytes(text.Literal, text.File)).Length, list.Capacity);
            return true;
        }

        if (literal is not ListExpression elements)
        {
            return false;
        }

        Measure(literal, elements.Elements.Count, list.Capacity);
        foreach (var element in elements.Elements)
        {
            FitElement(element.Value, list.Element, written);
        }

        return true;
    }

    private void FitElement(Expression element, CkType type, bool written)
    {
        if (written)
        {
            Coerce(element, type);
        }
        else
        {
            Expect(element, type);
        }
    }

    private static Expression Unwrap(Expression expression) =>
        expression is ParenExpression paren ? Unwrap(paren.Inner) : expression;

    /// <summary>A bare `List&lt;T&gt;` takes the measure of its literal.</summary>
    private static void Measure(Expression literal, int measure, int? bound)
    {
        if (measure > bound)
        {
            throw new DiagnosticException(literal.File, literal.Span, ErrorCodes.OverMeasure,
                $"the value measures {measure} but its declared size bound is {bound}",
                "Shorten the literal, or declare a larger bound.");
        }
    }
}
