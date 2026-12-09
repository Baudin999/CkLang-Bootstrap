using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A pipe as its steps in order, each a plain call on the value coming down. A step that takes every side coming down
/// runs untested. A step that takes only some reads the tag of the value once: on a side it takes, its parameter, or
/// the value its call passes, names the side where it lies and the step runs; on any other side the value leaves the
/// chain at once, written into the chain's value with that side's tag there, and goes to the join, so no later step
/// tests it or passes it on. A word is read into a word of its own, and a value stored in bytes is named where it lies;
/// the chain's first value, taken whole by a step whose call lends it, is named where it lies, a scalar's too, as the
/// direct call lends it. The last step's answer is handed on as the chain's value.
/// </summary>
public sealed class PipeTranslation(StoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// Runs <paramref name="pipe"/>, handing the last step's answer to <paramref name="last"/>. Each side that skips a
    /// step is written at <paramref name="into"/>, the chain's value of type <paramref name="chain"/>, which is null only
    /// for a chain that no side skips.
    /// </summary>
    public void Run(HirPipe pipe, Action<HirExpression> last, MirPlace? into = null, UnionType? chain = null) =>
        Step(pipe, 0, pipe.Operand, last, into, chain);

    /// <summary>The step of <paramref name="pipe"/> at <paramref name="index"/> on <paramref name="coming"/>, the value coming down, then the steps after it.</summary>
    private void Step(HirPipe pipe, int index, HirExpression coming, Action<HirExpression> last, MirPlace? into, UnionType? chain)
    {
        var step = pipe.Steps[index];
        var type = State.TypeOf(coming);
        var takes = State.Takes(step);
        var taken = UnionType.SidesOf(takes);
        var skipped = UnionType.SidesOf(type).Where(side => !taken.Contains(side)).ToList();
        if (skipped.Count == 0)
        {
            Whole(step, coming, takes);
            Ran(pipe, index, step, last, into, chain);
            return;
        }

        if (into is null || chain is null)
        {
            throw new InvalidOperationException("compiler bug: a chain whose sides skip a step answers a union, which is written where it lies");
        }

        var union = (UnionType)type;
        var at = stored.Place(coming);
        Frame.Builder.Chain([step],
            (_, holds, fails) => Frame.Builder.Seal(new MirBranch(stored.Data.Is(at, union, takes, negated: false), holds, fails)),
            _ =>
            {
                Sided(Binding(step), takes, stored.Data.Side(at, union, takes));
                Ran(pipe, index, step, last, into, chain);
            },
            () => stored.Data.Retag(at, union, skipped, chain, into));
    }

    /// <summary>The step's answer, handed on to the next step, or to <paramref name="last"/> after the last.</summary>
    private void Ran(HirPipe pipe, int index, HirPipeStep step, Action<HirExpression> last, MirPlace? into, UnionType? chain)
    {
        var answer = Answer(step);
        if (index == pipe.Steps.Count - 1)
        {
            last(answer);
            return;
        }

        Step(pipe, index + 1, answer, last, into, chain);
    }

    /// <summary>What runs <paramref name="step"/>, once its parameter is bound: a lambda's statements, then its tail, or the call of a function by its name.</summary>
    private HirExpression Answer(HirPipeStep step)
    {
        if (step.Lambda is not { } lambda)
        {
            return step.Step;
        }

        Frame.Body.Statements(lambda.Body.Statements);
        return lambda.Body.Tail ?? throw new InvalidOperationException("compiler bug: the checker let a lambda step through whose body answers no value");
    }

    /// <summary>The node the value <paramref name="step"/> takes is bound to: a lambda's parameter, or the value its call passes.</summary>
    private static HirNode Binding(HirPipeStep step) => step.Lambda is { } lambda ? lambda.Parameters[0] : ((HirCall)step.Step).Arguments[0];

    /// <summary>
    /// <paramref name="coming"/>, taken whole by <paramref name="step"/> as a value of <paramref name="type"/>: the
    /// chain's first value where the step's call lends it, named where it lies, and else a word read into a word of its
    /// own or a value stored in bytes named where it lies.
    /// </summary>
    private void Whole(HirPipeStep step, HirExpression coming, CkType type)
    {
        var binding = Binding(step);
        if (step.Step is HirCall call && State.Lends(call))
        {
            Frame.BindAt(binding, stored.Located(coming, type));
        }
        else if (type.Scalar)
        {
            Frame.Assign(Frame.Bind(binding, type), Frame.Body.Translate(coming));
        }
        else
        {
            Frame.BindAt(binding, stored.Place(coming));
        }
    }

    /// <summary>The sides of <paramref name="type"/> at <paramref name="at"/> as <paramref name="binding"/>: a word read into a word of its own, and a value stored in bytes named where it lies.</summary>
    private void Sided(HirNode binding, CkType type, MirPlace at)
    {
        if (type.Scalar)
        {
            Frame.Assign(Frame.Bind(binding, type), stored.Loaded(type, at));
        }
        else
        {
            Frame.BindAt(binding, at);
        }
    }
}
