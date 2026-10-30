using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>An `if` as the branch its condition takes, or as a chain of one test.</summary>
public sealed class BranchTranslation(Frame frame)
{
    private FunctionState State => frame.State;

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>, as
    /// <see cref="Tested"/> finds it; any other condition is a chain of one test, whose last arm is the `else` or nothing.
    /// </summary>
    public void Branch(HirIf choice, Action<HirBlock> each) =>
        Tested(choice, each, () => frame.Builder.Chain([choice], (test, holds, fails) => frame.Body.Branch(test.Condition, holds, fails),
            test => each(test.Then),
            () =>
            {
                if (choice.Otherwise is { } block)
                {
                    each(block);
                }
            }));

    /// <summary>
    /// <paramref name="choice"/>, an `if` with an `else` that a condition jumps on, as `a &amp;&amp; b` is: its condition
    /// jumps straight to the branch it takes, and <paramref name="each"/> ends each branch with a jump of its own, so the
    /// branches meet at no join. A branch known to run is handed on as <see cref="Tested"/> finds it.
    /// </summary>
    public void Jump(HirIf choice, Action<HirBlock> each) =>
        Tested(choice, each, () =>
        {
            var then = frame.Builder.NewBlock();
            var otherwise = frame.Builder.NewBlock();
            frame.Body.Branch(choice.Condition, then, otherwise);
            frame.Builder.Start(then);
            each(choice.Then);
            frame.Builder.Start(otherwise);
            each(choice.Otherwise!);
        });

    /// <summary>
    /// The branch of <paramref name="choice"/> that runs, handed to <paramref name="each"/>, when it is known; else
    /// <paramref name="test"/>, which tests the condition. A condition the checker knows takes its branch here, and the
    /// other branch translates to nothing; a decided `is` test's subject still does its work. A branch that does not run
    /// in this instance, as the then of `if t is Area &amp;&amp; n &gt; 0` where T has no Area, is dead too: the
    /// condition does its work, and the other branch runs.
    /// </summary>
    private void Tested(HirIf choice, Action<HirBlock> each, Action test)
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

        test();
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
