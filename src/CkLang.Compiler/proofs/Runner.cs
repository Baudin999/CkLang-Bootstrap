using CkLang.Compiler.Mir;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// The runs one proving pass asks for over <see cref="Program"/>, which no step of the pass changes: each function run
/// on the same words is run once, however many terms and calls ask how it ends or what one of its claims checks.
/// </summary>
public sealed class Runner(MirProgram program)
{
    private readonly Dictionary<MirFunction, List<(IReadOnlyList<Int128> Arguments, Runs Run)>> _runs =
        new(ReferenceEqualityComparer.Instance);

    public MirProgram Program => program;

    /// <summary>
    /// The run of <paramref name="function"/>, one of <see cref="Program"/> that
    /// <see cref="Runs.Runnable(MirFunction, TypeTable)"/> admits, on <paramref name="arguments"/>, run the first time
    /// it is asked for.
    /// </summary>
    public Runs Ran(MirFunction function, IReadOnlyList<Int128> arguments)
    {
        if (!_runs.TryGetValue(function, out var runs))
        {
            runs = [];
            _runs[function] = runs;
        }

        foreach (var (ranOn, run) in runs)
        {
            if (ranOn.SequenceEqual(arguments))
            {
                return run;
            }
        }

        var ran = Runs.Of(program, function, arguments);
        runs.Add(([.. arguments], ran));
        return ran;
    }
}
