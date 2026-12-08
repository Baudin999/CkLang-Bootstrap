using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Where the checker stands as it reads: the program it settles, whose phase writes each slot, the scopes open now,
/// and the sink it reports each refusal into. Every job of the checker writes what it settles through it.
/// </summary>
public sealed record CheckerState(CheckedProgram Program, Scopes Scopes, ErrorSink Sink)
{
    public HirPhase Phase => Program.Phase;

    /// <summary>What the compiler knows where the checker reads now: in dead code a raise is no refusal.</summary>
    public KnownValues Known => Scopes.Live ? Program.Known : Program.Known.Dead;

    /// <summary>Writes <paramref name="value"/> into <paramref name="slot"/> and answers it.</summary>
    public T Write<T>(Slot<T> slot, T value)
    {
        slot.Write(Phase, value);
        return value;
    }

    /// <summary>What the checker wrote into <paramref name="slot"/>.</summary>
    public T Read<T>(Slot<T> slot) => slot.Read(Phase);

    /// <summary>
    /// Writes <paramref name="type"/> as the type of <paramref name="expression"/>, once it is checked, and answers it.
    /// An expression that may build a variant and built none builds null: every reader after its check reads the same.
    /// A size expression its type takes that no instance holds is refused.
    /// </summary>
    public CkType Typed(HirExpression expression, CkType type)
    {
        ComputedSizes.Require(type, expression, Sink);
        Write(expression.Type, type);
        BuildsNone(expression);
        return type;
    }

    /// <summary>Writes that <paramref name="expression"/>, checked, builds no variant when it may build one and its check wrote none.</summary>
    public void BuildsNone(HirExpression expression)
    {
        if (expression is IHirBuilds { Builds: var builds } && !builds.Holds(Phase))
        {
            Write(builds, null);
        }
    }

    /// <summary>The traits <paramref name="parameter"/> has where the checker reads now.</summary>
    public IReadOnlyList<HirTrait> Given(TypeParameter parameter) => Scopes.Narrowing.Given(parameter, Program.Known.Narrower);
}
