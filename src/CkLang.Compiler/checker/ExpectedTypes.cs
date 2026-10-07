using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The two ways a value meets the type its place expects. <see cref="Expect"/> is exact: a field, an operand, a
/// `with mut`. <see cref="Coerce"/> is a written target, `::` or an annotated `let`, which converts within a class. In
/// both, an expected literal, as <see cref="ExpectedLiterals"/> lists them, takes the expected type when it fits: a string
/// or list literal takes its bound, as long as its content fits, and a variant named bare its data type when
/// <paramref name="variant"/> finds it there. An `if` hands the expected type down to the value of each branch, which
/// <paramref name="branches"/> checks; its type is the one they agree on. The type of any other value comes from
/// <paramref name="type"/>, the typer's answer, which its owner hands in. A comprehension fits like a list literal:
/// <paramref name="comprehend"/> checks it, its body's value fitted to the element type, and answers the most elements
/// it writes, which the capacity must hold.
/// </summary>
public sealed class ExpectedTypes(CheckedProgram program, Func<Expression, CkType> type,
    Func<ComprehensionExpression, Func<Expression, CkType>, Int128> comprehend,
    Func<IfExpression, Func<Expression, CkType>, CkType> branches, Func<Expression, DataType, bool> variant)
{
    private const string OpenBoundedConversion =
        "Converting a bounded value into another bound is not settled for inline storage; it is an open question.";

    public void Expect(Expression expression, CkType expected)
    {
        var actual = Fitted(expression, expected, written: false) ?? type(expression);
        if (actual != expected)
        {
            throw new DiagnosticException(expression.File, expression.Span,
                $"this is {actual}, but {expected} is expected here", "Write a value of the expected type.");
        }
    }

    public void Coerce(Expression expression, CkType target)
    {
        var actual = Fitted(expression, target, written: true) ?? type(expression);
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

    /// <summary>
    /// The type an expected literal takes from <paramref name="expected"/>, or the type an `if` answers once its
    /// branches took it; the parentheses around either take it too. Null for any other value, which its own type types.
    /// </summary>
    private CkType? Fitted(Expression expression, CkType expected, bool written)
    {
        var literal = ExpectedLiterals.Unwrap(expression);
        var fitted = literal is IfExpression conditional
            ? branches(conditional, value => Fitted(value, expected, written) ?? type(value))
            : Fits(literal, expected, written) ? expected : null;
        if (fitted is null)
        {
            return null;
        }

        for (var at = expression; at is ParenExpression paren; at = paren.Inner)
        {
            program.Types.Note(at, fitted);
        }

        return program.Types.Note(literal, fitted);
    }

    /// <summary>
    /// Whether <paramref name="literal"/> takes its type from <paramref name="expected"/>: a list literal or a
    /// comprehension into a list, a string literal into a list of byte, or a variant named bare into its data type. A
    /// string literal is a list literal written in quotes: its bytes are the elements of a list of byte.
    /// </summary>
    private bool Fits(Expression literal, CkType expected, bool written)
    {
        if (expected is DataType data)
        {
            return variant(literal, data);
        }

        if (expected is ListType bound && literal is ComprehensionExpression comprehension)
        {
            Comprehend(comprehension, bound, written);
            return true;
        }

        if (expected is ListType { HoldsText: true } text && literal is StringExpression quoted)
        {
            Measure(literal, program.Strings.Note(quoted, StringLiterals.Bytes(quoted.Literal, quoted.File)).Length, text.Capacity);
            return true;
        }

        if (expected is not ListType list || literal is not ListExpression elements)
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
        Measure(comprehension, comprehend(comprehension, element =>
        {
            FitElement(element, list.Element, written);
            return list.Element;
        }), list.Capacity);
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

    /// <summary>
    /// A bare `List&lt;T&gt;` takes the measure of its literal. A comprehension measures one element per iteration of
    /// its `for`.
    /// </summary>
    private static void Measure(Expression literal, Int128 measure, int? bound)
    {
        if (measure > bound)
        {
            throw new DiagnosticException(literal.File, literal.Span,
                $"the value measures {measure} but its declared size bound is {bound}",
                $"Declare a bound of at least {measure}, or write fewer elements.", code: ErrorCodes.OverMeasure);
        }
    }
}
