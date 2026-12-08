using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Holds every size expression a type takes, as `64 - n` of `List&lt;byte, 64 - n&gt;` or `a + b` of
/// `Decimal&lt;a + b&gt;`, to the rules of sizes at each instance: no subtraction falls below zero, and the number it
/// reduces to is one its value parameter's type holds, as `Decimal&lt;65535&gt; * Decimal&lt;1&gt;` would take 65536
/// places, past what `Size` holds. One whose value parameters are pinned where it is written is held where the checker
/// types it, and one in a generic function once the call graph knows each instance of it.
/// </summary>
public static class ComputedSizes
{
    /// <summary>Refuses <paramref name="type"/>, the type of <paramref name="at"/>, when a size expression it takes is refused.</summary>
    public static void Require(CkType type, HirNode at, ErrorSink sink) => Require(type, at, "", sink);

    /// <summary>
    /// Refuses the first parameter or expression of the body of <paramref name="function"/> whose type takes a
    /// size expression that is refused in an instance <paramref name="program"/>'s call graph pins it to.
    /// </summary>
    public static void RequireInstances(HirFn function, CheckedProgram program, ErrorSink sink)
    {
        var generics = program.Read(function.Generics) ?? [];
        if (generics.Count == 0 || function.Body is not { } body)
        {
            return;
        }

        var computing = Typed(function, body, program).Where(typed => Substitution.Computed(typed.Type).Any()).ToList();
        foreach (var pinned in computing.Count == 0 ? [] : program.Calls.Instances(function, program))
        {
            var instance = $" in the instance of `{function.Name.Text}` at {string.Join(", ", generics.Zip(pinned, (parameter, type) => $"{parameter.Name} = {type}"))}";
            foreach (var (at, type) in computing)
            {
                Require(Substitution.Of(type, function, pinned), at, instance, sink);
            }
        }
    }

    /// <summary>
    /// What <paramref name="refused"/> takes that no instance holds: the subtraction that falls below zero, or the number
    /// past what its type holds.
    /// </summary>
    public static string Taken(ComputedSize refused)
    {
        if (refused.Below is { } below)
        {
            return $"{below}, which falls below zero";
        }

        return $"{refused.Value}, past what a `{refused.Kind}` holds, {refused.Kind.Min} to {refused.Kind.Max}";
    }

    /// <summary>The help a refusal of <paramref name="refused"/> gives, and its code.</summary>
    public static (string Help, string Code) Rule(ComputedSize refused)
    {
        if (refused.Below is not null)
        {
            return ("A size is a natural number: a subtraction stands only where what it takes away is at most what it takes it from.",
                ErrorCodes.SizeBelowZero);
        }

        return ("A size is a number of its value parameter's type: pass values whose numbers it holds.", ErrorCodes.SizePastItsType);
    }

    /// <summary>
    /// Each parameter and each expression of the body of <paramref name="function"/>, checked, with its type. Its result is
    /// the type of each call of it, which the caller holds.
    /// </summary>
    private static IEnumerable<(HirNode At, CkType Type)> Typed(HirFn function, HirBlock body, CheckedProgram program)
    {
        foreach (var parameter in function.Signature.Parameters.Parameters.Where(parameter => parameter.Stored.Holds(program.Phase)))
        {
            yield return (parameter, program.StoredOf(parameter));
        }

        foreach (var expression in body.Nodes.OfType<HirExpression>().Where(expression => expression.Type.Holds(program.Phase)))
        {
            if (program.Read(expression.Type) is { } type)
            {
                yield return (expression, type);
            }
        }
    }

    private static void Require(CkType type, HirNode at, string instance, ErrorSink sink)
    {
        if (Substitution.Computed(type).FirstOrDefault(expression => expression.Outside) is not { } refused)
        {
            return;
        }

        var (help, code) = Rule(refused);
        throw Refuse.At(sink, at.Span, $"`{Spans.Text(at.Span)}` is a `{type}`{instance}, and it takes {Taken(refused)}", help, code);
    }
}
