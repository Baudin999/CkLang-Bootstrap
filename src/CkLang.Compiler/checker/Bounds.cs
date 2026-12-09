using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the bound of a `while` and of a `rec`: the most passes a loop takes or levels a function recurses, a positive
/// `Int` known when the program is built, or for a `while` an integer value parameter each instance pins.
/// </summary>
public sealed class Bounds(CheckerState state, TypeChecker checker)
{
    /// <summary>
    /// The most passes of a `while` or levels of a `rec`, its <paramref name="bound"/>: an integer literal, an `Int`, or
    /// a read of a constant of an integer type, whose value is known when the program is built. It is a positive `Int`,
    /// since a loop takes one pass and a function runs one level at least. <paramref name="kind"/> names the bound in a
    /// refusal, as `iteration`, and <paramref name="most"/> what it counts, as `iterations this loop may take`.
    /// </summary>
    public Int128 Most(HirExpression bound, string kind, string most)
    {
        var help = $"Write the most {most}, a number from 1 up, or a constant of an integer type that holds it, as `steps` of `const steps: Int = 16;`.";
        if (bound is HirInteger)
        {
            checker.Expect(bound, state.Program.Items.Int);
        }
        else
        {
            RequireIntegerConstant(bound, kind, help);
        }

        if (bound.Accept(state.Program.Known) is not { } value)
        {
            throw Refuse.At(state.Sink, bound, $"the {kind} bound `{Spans.Text(bound)}` is not known when the program is built",
                help, ErrorCodes.SizeNotConstant);
        }

        if (value <= 0 || !state.Program.Items.Int.Holds(value))
        {
            throw Refuse.At(state.Sink, bound, $"the {kind} bound `{Spans.Text(bound)}`, {value}, is not a positive Int",
                help, ErrorCodes.BoundNotPositive);
        }

        return value;
    }

    /// <summary>
    /// The most passes of a `while`, its <paramref name="bound"/>: a number <see cref="Most"/> takes, or null when it is a
    /// value parameter of an integer type, as `n` of `impl&lt;n: Size&gt;`, which each instance pins, so the instance
    /// counts to its own number and lowering reads it there.
    /// </summary>
    public Int128? Passes(HirExpression bound)
    {
        if (Counting(bound) is not null)
        {
            bound.Accept(checker);
            return null;
        }

        return Most(bound, "iteration", "iterations this loop may take");
    }

    /// <summary>
    /// The value parameter of an integer type <paramref name="bound"/> reads, as `n` of `fn f&lt;n: Size&gt;`, which a
    /// `while` and a `for` count to in each instance; null for any other bound.
    /// </summary>
    public TypeParameter? Counting(HirExpression bound)
    {
        if (bound is not HirName { Symbol.Value: TypeParameterSymbol symbol })
        {
            return null;
        }

        if (checker.Written.Parameter(symbol) is not TypeParameter { Value: IntegerType } parameter)
        {
            return null;
        }

        return parameter;
    }

    /// <summary>
    /// Refuses <paramref name="bound"/>, a bound that is no literal, unless it reads a constant of an integer type. A name
    /// the resolver refused is reported once already.
    /// </summary>
    private void RequireIntegerConstant(HirExpression bound, string kind, string help)
    {
        if (Named.Unresolved(bound))
        {
            throw new ReportedRefusal();
        }

        if (Named.Constant(bound) is not { } constant)
        {
            throw Refuse.At(state.Sink, bound, $"the {kind} bound `{Spans.Text(bound)}` is no number and no constant", help,
                ErrorCodes.SizeNotConstant);
        }

        var type = bound.Accept(checker);
        if (type is not IntegerType)
        {
            throw Refuse.At(state.Sink, bound,
                $"the {kind} bound `{Spans.Text(bound)}` names the constant `{constant.Name.Text}`, a `{type}`, and a bound is an integer",
                help, ErrorCodes.SizeNotConstant);
        }
    }
}
