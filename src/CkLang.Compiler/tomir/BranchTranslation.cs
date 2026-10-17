using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>An `if` as the branch its condition takes, or as a chain of one test.</summary>
public sealed class BranchTranslation(Frame frame)
{
    private FunctionState State => frame.State;

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>. A
    /// condition the checker knows takes its branch here, and the other branch translates to nothing; a decided `is`
    /// test's subject still does its work. A branch that does not run in this instance, as the then of
    /// `if t is Area &amp;&amp; n &gt; 0` where T has no Area, is dead too: the condition does its work, and the other
    /// branch runs. Any other condition is a chain of one test, whose last arm is the `else` or nothing.
    /// </summary>
    public void Branch(HirIf choice, Action<HirBlock> each)
    {
        if (State.Picks(choice, out var taken, out var decided))
        {
            Take(decided?.Subject, taken, each);
            return;
        }

        if (!State.Runs(choice.Then) || (choice.Otherwise is { } other && !State.Runs(other)))
        {
            Take(choice.Condition, State.Runs(choice.Then) ? choice.Then : choice.Otherwise, each);
            return;
        }

        frame.Builder.Chain([choice], test => frame.Body.Translate(test.Condition), test => each(test.Then),
            () =>
            {
                if (choice.Otherwise is { } block)
                {
                    each(block);
                }
            });
    }

    /// <summary>The work of <paramref name="work"/>, when present, then <paramref name="taken"/>, the one branch that runs, when present.</summary>
    private void Take(HirExpression? work, HirBlock? taken, Action<HirBlock> each)
    {
        if (work is not null)
        {
            frame.Body.Evaluate(work);
        }

        if (taken is not null)
        {
            each(taken);
        }
    }
}
