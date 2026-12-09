using System.Globalization;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks what a written `::<T>` converts, and words the help of a mismatch that a conversion would mend. A value
/// converts within a class and loses nothing, by <see cref="Widening"/>: integers the proofs show fit, numbers into
/// types that hold them exactly, a union into a larger union side by side, lists into larger bounds, an instance of a
/// type into another whose every part converts, or that differs in a number no part holds where the type's `widen` says
/// how, as a `Decimal` into more places. A newtype converts to and from its
/// representation inside the package that declares it. Any conversion that rounds is a named function, never a `::<T>`.
/// </summary>
public sealed class Coercions(CheckerState state, TypeChecker checker)
{
    /// <summary>
    /// The text of <paramref name="expression"/> as the value a `::<T>` converts: in parentheses unless it is a name, a
    /// call, a field or an index read, a `::<T>`, or in parentheses already.
    /// </summary>
    internal static string Converted(HirExpression expression)
    {
        var text = Spans.Text(expression);
        return Places.Postfix(expression) || expression is HirCoercion || expression.Parens.Value is not null ? text : $"({text})";
    }

    /// <summary>
    /// A value meets the written `::<T>` of <paramref name="coercion"/>. An integer narrows there, where the proofs show it fits, and a Char converts into
    /// an integer type as its leaf, an unsigned 32-bit integer, does, and into nothing else. A newtype converts from its
    /// representation and into it, so its every value has an exact value on the other side. An integer literal converts
    /// into a float type as the one value it writes. Every other value converts by <see cref="Fit"/>, the one rule its
    /// parts follow too. An expected literal takes the target type, or the representation of a newtype target, when it
    /// fits, as in <see cref="TypeChecker.Expect"/>.
    /// </summary>
    public void Coerce(HirCoercion coercion, CkType target)
    {
        var expression = coercion.Value;
        var expected = target is DistinctType distinct ? distinct.Representation : target;
        var actual = checker.Fitted(expression, expected) ?? Refuse.Usable(expression.Accept(checker));
        if (actual == target)
        {
            return;
        }

        if (DistinctType.Wrapping(actual, target) is { } newtype)
        {
            RequirePackage(expression, newtype);
            return;
        }

        if (target is CharType)
        {
            throw Refuse.At(state.Sink, expression, $"this is {actual}, and `::<Char>` converts no other type into a Char",
                "A char literal writes a Char, as in `'a'`. Whether an integer narrows into a Char is not decided yet.", ErrorCodes.CoercionIntoChar);
        }

        if (actual is IntegerType or CharType && target is IntegerType integer)
        {
            state.Known.Held(expression, integer, Spans.Written(expression));
            return;
        }

        if (actual is CharType)
        {
            throw Refuse.At(state.Sink, expression, $"this is {actual}, which does not convert into {target}",
                "A Char converts into an integer type, as `::<u32>` does.", ErrorCodes.Mismatch);
        }

        // A literal converts as the one value it writes: exactly, or refused.
        if (actual is IntegerType && target is FloatType real && expression is HirInteger literal && literal.Accept(state.Known) is { } value)
        {
            if (real.Format.Holds(value))
            {
                return;
            }

            throw Refuse.At(state.Sink, expression,
                $"`{Spans.Text(literal.Span)}` is no {real} exactly: the nearest {real} is {real.Format.Nearest(value).ToString(CultureInfo.InvariantCulture)}",
                Widening.LossyHelp, ErrorCodes.LossyCoercion);
        }

        Fit(coercion, actual, target);
    }

    /// <summary>
    /// Refuses <paramref name="coercion"/> where a value of <paramref name="from"/> does not convert into
    /// <paramref name="into"/> by <see cref="Widening"/>, the one rule the value and each of its parts follow; where it
    /// does, it calls each `widen` the rule names, as <see cref="Widen"/> says.
    /// </summary>
    private void Fit(HirCoercion coercion, CkType from, CkType into)
    {
        var expression = coercion.Value;
        var calls = new List<Widener>();
        if (state.Program.Widening.Unfit(from, into, null, Converted(expression), calls) is not { } refusal)
        {
            Widen(coercion, from, into, calls);
            return;
        }

        var help = refusal.Help ?? Represented(expression, from, into) ?? "A conversion stays within one class: integers, truth, text, lists, or one record.";
        throw Refuse.At(state.Sink, expression, refusal.Message, help, refusal.Code);
    }

    /// <summary>
    /// The calls <paramref name="coercion"/> makes of each of <paramref name="calls"/>, the `widen` of a type it converts
    /// its value or a part of it by. Its value is known through the body of that `widen` where the value it converts is
    /// known, and a run that raises is refused here, where the program wrote the conversion. A constant whose value is so
    /// known is built when the program is built, and calls nothing.
    /// </summary>
    private void Widen(HirCoercion coercion, CkType from, CkType into, List<Widener> calls)
    {
        if (calls.Count == 0)
        {
            return;
        }

        var known = state.Known.Converted(coercion, from, into);
        if (known is not null && state.Scopes.Caller is null)
        {
            return;
        }

        state.Program.Calls.Widen(coercion, calls, state.Scopes);
    }

    /// <summary>
    /// Refuses <paramref name="expression"/>, which `::&lt;T&gt;` coerces between <paramref name="newtype"/> and its
    /// representation, when the package that declares the newtype is not the one the coercion is written in: outside it
    /// the newtype is a type of its own, which its package's operators and conversions alone reach.
    /// </summary>
    private void RequirePackage(HirExpression expression, DistinctType newtype)
    {
        if (!Coerces(newtype, expression))
        {
            throw Refuse.At(state.Sink, expression, $"`{newtype}` is a newtype the stdlib declares, and `::<T>` converts it to and from `{newtype.Representation}` there alone",
                "Outside its package a newtype is a type of its own: reach it through the operators and the named conversions it declares.",
                ErrorCodes.NewtypeOutsideItsPackage);
        }
    }

    /// <summary>Whether `::&lt;T&gt;` written at <paramref name="at"/> converts <paramref name="newtype"/> to and from its representation: the package that declares it holds it.</summary>
    private bool Coerces(DistinctType newtype, HirNode at) =>
        state.Program.Roster.InProgram(newtype.Declaration) == state.Program.Roster.InProgram(at);

    /// <summary>
    /// The help for <paramref name="expression"/>, a value of <paramref name="actual"/>, where
    /// <paramref name="expected"/> is wanted when either is a distinct type the coercion here reaches, which converts
    /// from its representation and into it alone; else null.
    /// </summary>
    internal string? Represented(HirExpression expression, CkType actual, CkType expected)
    {
        if (actual is DistinctType from && Coerces(from, expression))
        {
            return $"`{from}` is a newtype over `{from.Representation}`, and converts into it alone, as in `{Converted(expression)}::<{from.Representation.Source}>`.";
        }

        if (expected is DistinctType into && Coerces(into, expression))
        {
            return $"`{into}` is a newtype over `{into.Representation}`, and converts from it alone, as in `{Converted(expression)}::<{into.Source}>`.";
        }

        return null;
    }
}
