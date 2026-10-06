using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The two ways a value meets the type its place expects. <see cref="Expect"/> is exact: a field, an operand, a
/// `with mut`. <see cref="Coerce"/> is a written target, `::` or an annotated `let`, which converts within a class. In
/// both, a string or list literal takes its bound from the expected type, as long as its content fits. The type of any
/// other value comes from <paramref name="type"/>, the typer's answer, which its owner hands in. A comprehension fits
/// like a list literal: <paramref name="comprehend"/> checks it, its body's value fitted to the element type, and
/// answers the most elements it writes, which the capacity must hold.
/// </summary>
public sealed class ExpectedTypes(CheckedProgram program, Func<Expression, CkType> type,
    Func<ComprehensionExpression, Func<Expression, CkType>, Int128> comprehend)
{
    private const string OpenBoundedConversion =
        "Converting a bounded value into another bound is not settled for inline storage; it is an open question.";

    public void Expect(Expression expression, CkType expected)
    {
        if (FitsLiteral(expression, expected, written: false))
        {
            return;
        }

        var actual = type(expression);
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

        var actual = type(expression);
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
            : new DiagnosticException(expression.File, expression.Span,
                $"this is {actual}, which does not convert into {target}",
                "A conversion stays within one class: integers, truth, text, lists, or one record.",
                code: ErrorCodes.Mismatch);
    }

    /// <summary>When the compiler knows the value, the target type must hold it.</summary>
    public void RequireHeld(Expression expression, IntegerType target)
    {
        if (expression.Accept(program.Known) is { } value)
        {
            KnownValues.Fit(value, target, expression);
        }
    }

    /// <summary>A literal fitted to its expected type takes that type, and so do the parentheses around it.</summary>
    private bool FitsLiteral(Expression expression, CkType expected, bool written)
    {
        var literal = ExpectedLiterals.Unwrap(expression);
        if (expected is not ListType list || !Fits(literal, list, written))
        {
            return false;
        }

        for (var at = expression; at is ParenExpression paren; at = paren.Inner)
        {
            program.Types.Note(at, expected);
        }

        program.Types.Note(literal, expected);
        return true;
    }

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="list"/>: a list literal, a comprehension,
    /// or a string literal into a list of byte. A string literal is a list literal written in quotes: its bytes are the
    /// elements of a list of byte.
    /// </summary>
    private bool Fits(Expression literal, ListType list, bool written)
    {
        if (literal is ComprehensionExpression comprehension)
        {
            Comprehend(comprehension, list, written);
            return true;
        }

        if (literal is StringExpression text)
        {
            if (list.HoldsText)
            {
                Measure(literal, program.Strings.Note(text, StringLiterals.Bytes(text.Literal, text.File)).Length, list.Capacity);
            }

            return list.HoldsText;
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

    /// <summary>A comprehension writes at most one element per iteration, and the capacity holds every one of them.</summary>
    private void Comprehend(ComprehensionExpression comprehension, ListType list, bool written)
    {
        var bound = comprehend(comprehension, element =>
        {
            FitElement(element, list.Element, written);
            return list.Element;
        });
        if (bound > list.Capacity)
        {
            throw new DiagnosticException(comprehension.File, comprehension.Span,
                $"this comprehension writes up to {bound} elements, but its declared size bound is {list.Capacity}",
                $"Declare a bound of at least {bound}: a comprehension may write one element per iteration of its `for`.",
                code: ErrorCodes.OverMeasure);
        }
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

    /// <summary>A bare `List&lt;T&gt;` takes the measure of its literal.</summary>
    private static void Measure(Expression literal, int measure, int? bound)
    {
        if (measure > bound)
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"the value measures {measure} but its declared size bound is {bound}",
                "Shorten the literal, or declare a larger bound.", code: ErrorCodes.OverMeasure);
        }
    }
}
