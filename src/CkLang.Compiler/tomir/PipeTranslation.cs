using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A pipe as its steps in order, each a plain call on the value coming down. A step that takes every side coming down
/// runs untested. A step that takes only some reads the tag of the value once: on a side it takes, its parameter, or
/// the value its call passes, names the side where it lies and the step runs; on any other side the value leaves the
/// chain at once, written as the chain's value, and goes to the join, so no later step tests it or passes it on. A word
/// is read into a word of its own, and a value stored in bytes is named where it lies; a lambda step's parameter takes a
/// value that is no union as a `let` of its type would, widened; the chain's first value, or the one side of it a step
/// whose call lends it takes, is named where it lies, a scalar's too, as the direct call lends it, so the call writes it
/// there. The last step's answer is handed on as the chain's value.
/// </summary>
public sealed class PipeTranslation(StoredTranslation stored)
{
    private Frame Frame => stored.Frame;
    private FunctionState State => stored.Frame.State;

    /// <summary>
    /// Runs <paramref name="pipe"/>, a value stored in bytes of type <paramref name="chain"/>, written at
    /// <paramref name="into"/>: the last step's answer by <paramref name="last"/>, and each side that skips a step there,
    /// with its tag where the chain is a union.
    /// </summary>
    public void Into(HirPipe pipe, Action<HirExpression> last, MirPlace into, CkType chain) =>
        Step(pipe, 0, pipe.Operand, last, (at, union, skipped) => Skipped(at, union, skipped, chain, into));

    /// <summary>
    /// Runs <paramref name="pipe"/>, a word written into <paramref name="into"/>: the last step's answer by
    /// <paramref name="last"/>, and a side that skips a step, which is then the chain's one type, read out of its union.
    /// </summary>
    public void Into(HirPipe pipe, Action<HirExpression> last, MirLocal into) =>
        Step(pipe, 0, pipe.Operand, last, (at, union, skipped) => Frame.Assign(into, stored.Loaded(skipped[0], stored.Data.Side(at, union, skipped[0]))));

    /// <summary>Runs <paramref name="pipe"/> of type Unit for what it does: the last step's answer by <paramref name="last"/>, and a side that skips, Unit, holds no byte.</summary>
    public void Perform(HirPipe pipe, Action<HirExpression> last) =>
        Step(pipe, 0, pipe.Operand, last, (_, _, _) => { });

    /// <summary>
    /// The sides <paramref name="skipped"/> of the value of <paramref name="union"/> at <paramref name="at"/>, written at
    /// <paramref name="into"/> as the chain's value of <paramref name="chain"/>: retagged into a union, or moved whole
    /// where the chain is that one side.
    /// </summary>
    private void Skipped(MirPlace at, UnionType union, IReadOnlyList<CkType> skipped, CkType chain, MirPlace into)
    {
        if (chain is UnionType joined)
        {
            stored.Data.Retag(at, union, skipped, joined, into);
            return;
        }

        stored.Moved(chain, stored.Data.Side(at, union, chain), into);
    }

    /// <summary>
    /// The step of <paramref name="pipe"/> at <paramref name="index"/> on <paramref name="coming"/>, the value coming
    /// down, then the steps after it. Where it takes only some sides, <paramref name="skip"/> writes the others as the
    /// chain's value.
    /// </summary>
    private void Step(HirPipe pipe, int index, HirExpression coming, Action<HirExpression> last, Action<MirPlace, UnionType, IReadOnlyList<CkType>> skip)
    {
        var step = pipe.Steps[index];
        var type = State.TypeOf(coming);
        var takes = State.Takes(step);
        var taken = UnionType.SidesOf(takes);
        var skipped = UnionType.SidesOf(type).Where(side => !taken.Contains(side)).ToList();
        if (skipped.Count == 0)
        {
            Whole(step, coming, type);
            Ran(pipe, index, step, last, skip);
            return;
        }

        var union = (UnionType)type;
        var at = stored.Place(coming);
        Frame.Builder.Chain([step],
            (_, holds, fails) => Frame.Builder.Seal(new MirBranch(stored.Data.Is(at, union, takes, negated: false), holds, fails)),
            _ =>
            {
                Sided(step, takes, stored.Data.Side(at, union, takes));
                Ran(pipe, index, step, last, skip);
            },
            () => skip(at, union, skipped));
    }

    /// <summary>The step's answer, handed on to the next step, or to <paramref name="last"/> after the last.</summary>
    private void Ran(HirPipe pipe, int index, HirPipeStep step, Action<HirExpression> last, Action<MirPlace, UnionType, IReadOnlyList<CkType>> skip)
    {
        var answer = Answer(step);
        if (index == pipe.Steps.Count - 1)
        {
            last(answer);
            return;
        }

        Step(pipe, index + 1, answer, last, skip);
    }

    /// <summary>What runs <paramref name="step"/>, once its parameter is bound: the call of a function by its name, or a lambda step's statements, then its tail.</summary>
    private HirExpression Answer(HirPipeStep step)
    {
        if (step is HirNamedStep named)
        {
            return named.Call;
        }

        var body = ((HirLambdaStep)step).Body;
        Frame.Body.Statements(body.Statements);
        return body.Tail ?? throw new InvalidOperationException("compiler bug: the checker let a lambda step through whose body answers no value");
    }

    /// <summary>The node the value <paramref name="step"/> takes is bound to: a lambda step's parameter, or the value its call passes.</summary>
    private static HirNode Binding(HirPipeStep step)
    {
        if (step is HirLambdaStep lambda)
        {
            return lambda.Parameters[0];
        }

        return ((HirNamedStep)step).Piped;
    }

    /// <summary>
    /// <paramref name="coming"/>, of <paramref name="type"/>, taken whole by <paramref name="step"/>: the chain's first
    /// value named where it lies where the step's call lends it; a lambda step's parameter a word converted into its own
    /// type; and else a word read into a word of its own, or a value stored in bytes named where it lies.
    /// </summary>
    private void Whole(HirPipeStep step, HirExpression coming, CkType type)
    {
        var binding = Binding(step);
        if (Lent(step))
        {
            Frame.BindAt(binding, stored.Located(coming, type));
        }
        else if (!type.Scalar)
        {
            Frame.BindAt(binding, stored.Place(coming));
        }
        else if (step is HirLambdaStep lambda)
        {
            var declared = State.StoredOf(lambda.Parameters[0]);
            Frame.Assign(Frame.Bind(binding, declared), Frame.Body.Converted(coming, declared));
        }
        else
        {
            Frame.Assign(Frame.Bind(binding, type), Frame.Body.Translate(coming));
        }
    }

    /// <summary>
    /// The sides of <paramref name="type"/> at <paramref name="at"/> as the value <paramref name="step"/> takes: named
    /// where they lie where the step's call lends them, a word's too, so the call writes the side where it lies in the
    /// chain's first value; else a word read into a word of its own, and a value stored in bytes named where it lies.
    /// </summary>
    private void Sided(HirPipeStep step, CkType type, MirPlace at)
    {
        var binding = Binding(step);
        if (type.Scalar && !Lent(step))
        {
            Frame.Assign(Frame.Bind(binding, type), stored.Loaded(type, at));
            return;
        }

        Frame.BindAt(binding, at);
    }

    /// <summary>Whether <paramref name="step"/> is a call that lends the value coming down to a mut parameter, which the checker lets only the first step's do.</summary>
    private bool Lent(HirPipeStep step) => step is HirNamedStep named && State.Lends(named.Call);
}
