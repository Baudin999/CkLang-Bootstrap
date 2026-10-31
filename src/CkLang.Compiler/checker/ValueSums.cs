using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds every sum of value parameters a type takes, as `a + b` of `Decimal&lt;a + b&gt;`, to what its value
/// parameter's type holds, at each instance: `Decimal&lt;65535&gt; * Decimal&lt;1&gt;` would take 65536 places, past
/// what `Size` holds. A sum whose terms are pinned where it is written is held where the checker types it, and one in
/// a generic function once the call graph knows each instance of it.
/// </summary>
public static class ValueSums
{
    /// <summary>Refuses <paramref name="type"/>, the type of <paramref name="at"/>, when a sum it takes adds up past its type.</summary>
    public static void Require(CkType type, HirNode at, ErrorSink sink) => Require(type, at, "", sink);

    /// <summary>
    /// Refuses the first expression of the body of <paramref name="function"/> whose type takes a sum that adds up past
    /// its type in an instance <paramref name="program"/>'s call graph pins it to.
    /// </summary>
    public static void RequireInstances(HirFn function, CheckedProgram program, ErrorSink sink)
    {
        var generics = program.Read(function.Generics) ?? [];
        if (generics.Count == 0 || function.Body is not { } body)
        {
            return;
        }

        var summed = Expressions(body).Where(expression => expression.Type.Holds(program.Phase))
            .Select(expression => (Expression: expression, Type: program.Read(expression.Type)))
            .Where(typed => typed.Type is { } type && Substitution.Sums(type).Any()).ToList();
        foreach (var pinned in summed.Count == 0 ? [] : program.Calls.Instances(function, program))
        {
            var instance = $" in the instance of `{function.Name.Text}` at {string.Join(", ", generics.Zip(pinned, (parameter, type) => $"{parameter.Name} = {type}"))}";
            foreach (var (expression, type) in summed)
            {
                Require(Substitution.Of(type!, function, pinned), expression, instance, sink);
            }
        }
    }

    private static void Require(CkType type, HirNode at, string instance, ErrorSink sink)
    {
        if (Substitution.Sums(type).FirstOrDefault(sum => sum.Past) is { } past)
        {
            throw Refuse.At(sink, at.Span,
                $"`{Refuse.Text(at.Span)}` is a `{type}`{instance}, and the sum it takes, {past}, is past what a `{past.Kind}` holds, {past.Kind.Min} to {past.Kind.Max}",
                "A sum of value parameters is a number of their type: pass values whose numbers add up to one it holds.",
                ErrorCodes.SumPastItsType);
        }
    }

    /// <summary>Every expression <paramref name="node"/> holds, the lambdas inside it among them.</summary>
    private static IEnumerable<HirExpression> Expressions(HirNode node) =>
        (node is HirExpression expression ? [expression] : Array.Empty<HirExpression>()).Concat(node.Children.SelectMany(Expressions));
}
