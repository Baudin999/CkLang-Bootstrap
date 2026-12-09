using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// One run of <see cref="Function"/>'s body on values known when compiling, as <see cref="KnownValues.Run"/> makes it
/// for a call whose every argument is known: what each parameter, each value parameter of its instance and each `let`
/// holds as the run goes. A value it does not hold is not known, and neither is the run's answer. A run that raises
/// raises whenever the call at <see cref="At"/> runs, so it is refused there, at the program's own line.
/// </summary>
public sealed class KnownRun
{
    /// <summary>The most steps a run takes, each statement and each iteration one, before its answer is left to the running program.</summary>
    public const int MostSteps = 1 << 20;

    /// <summary>The most runs that lie inside one another, a call in a body that runs inside another's.</summary>
    public const int MostDepth = 16;

    private readonly Dictionary<HirNode, Int128?> _held = new(ReferenceEqualityComparer.Instance);
    private readonly int[] _steps;

    private KnownRun(HirFn function, HirExpression at, int depth, int[] steps)
    {
        Function = function;
        At = at;
        Depth = depth;
        _steps = steps;
    }

    /// <summary>The function whose body runs.</summary>
    public HirFn Function { get; }

    /// <summary>The call the program wrote, where a raise of the run, or of a run inside it, is refused.</summary>
    public HirExpression At { get; }

    /// <summary>How many runs lie around this one: 0 for one a call the program wrote makes.</summary>
    public int Depth { get; }

    /// <summary>
    /// The run of <paramref name="function"/> at <paramref name="types"/>, one per type parameter of it, the impl's then its
    /// own, on <paramref name="arguments"/>, one per parameter, null where it is not known, for the call at
    /// <paramref name="at"/>, inside <paramref name="around"/> when a run makes it. A value parameter that is no number
    /// is not known. Null where the counts do not match the function's.
    /// </summary>
    public static KnownRun? Of(HirFn function, IReadOnlyList<CkType> types, IReadOnlyList<Int128?> arguments, HirExpression at, KnownRun? around)
    {
        var steps = around?._steps ?? [0];
        var run = new KnownRun(function, around?.At ?? at, (around?.Depth ?? -1) + 1, steps);
        var parameters = function.Signature.Parameters.Parameters;
        if (parameters.Count != arguments.Count)
        {
            return null;
        }

        for (var index = 0; index < parameters.Count; index++)
        {
            run._held[parameters[index]] = arguments[index];
        }

        var declared = TypeResolver.TypeParameters(function);
        if (declared.Count != types.Count)
        {
            return null;
        }

        for (var index = 0; index < declared.Count; index++)
        {
            run._held[declared[index]] = types[index] is ValueArgument { Number: { } number } ? number : null;
        }

        return run;
    }

    /// <summary>
    /// The value the run holds for what <paramref name="symbol"/> declares: a parameter, a value parameter or a `let`;
    /// null where it holds none, or holds one not known.
    /// </summary>
    public Int128? Read(Symbol? symbol)
    {
        if (Declaration(symbol) is not { } declaration)
        {
            return null;
        }

        return _held.GetValueOrDefault(declaration);
    }

    /// <summary>Whether <paramref name="symbol"/> declares a value of this run's body, which the run alone holds.</summary>
    public bool Owns(Symbol? symbol) => Declaration(symbol) is not null;

    /// <summary>The `let` <paramref name="let"/> declares, or `mut … with` writes, now holding <paramref name="value"/>, null where it is not known.</summary>
    public void Write(HirLet let, Int128? value) => _held[let] = value;

    /// <summary>One more step of every run around this one too; false once they took <see cref="MostSteps"/>.</summary>
    public bool Step()
    {
        _steps[0]++;
        return _steps[0] <= MostSteps;
    }

    /// <summary>
    /// The refusal at <see cref="At"/> of a run that raises, where <paramref name="why"/> says how, under
    /// <paramref name="code"/>: the program's call raises whenever it runs.
    /// </summary>
    public ReportedRefusal Raised(ErrorSink sink, string why, string code) =>
        Refuse.At(sink, At, $"`{Spans.Text(At.Span)}` raises whenever it runs: it runs `{Function.Name.Text}`, which runs at compile time on what is known of it, and there {why}",
            "Convert a value the type's own rule keeps, or convert it by a named function that says what happens past it.", code);

    /// <summary>The node that declares what <paramref name="symbol"/> names when it is a value of this run's body; else null.</summary>
    private static HirNode? Declaration(Symbol? symbol)
    {
        if (symbol is ParameterSymbol parameter)
        {
            return parameter.Parameter;
        }

        if (symbol is TypeParameterSymbol value)
        {
            return value.Declaration;
        }

        return Named.Let(symbol);
    }
}
