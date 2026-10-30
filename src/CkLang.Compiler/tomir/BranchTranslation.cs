using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// An `if` as a chain of one test, or as the one branch that runs in this instance. Every condition is tested at run
/// time, whatever the checker knows of it; only a type test on a type parameter, which each instance decides, leaves a
/// branch that is no code of the instance.
/// </summary>
public sealed class BranchTranslation(Frame frame)
{
    private FunctionState State => frame.State;

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>: a chain of
    /// one test, whose last arm is the `else` or nothing, unless <see cref="Instanced"/> finds the one branch that runs.
    /// </summary>
    public void Branch(HirIf choice, Action<HirBlock> each) =>
        Instanced(choice, each, () => frame.Builder.Chain([choice], (test, holds, fails) => frame.Body.Branch(test.Condition, holds, fails),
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
    /// branches meet at no join, unless <see cref="Instanced"/> finds the one branch that runs.
    /// </summary>
    public void Jump(HirIf choice, Action<HirBlock> each) =>
        Instanced(choice, each, () =>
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
    /// <paramref name="test"/>, which tests the condition of <paramref name="choice"/>, unless one of its branches does
    /// not run in this instance, as the then of `if t is Area &amp;&amp; n &gt; 0` where T has no Area: then the condition
    /// does its work, and the other branch, when present, is handed to <paramref name="each"/>.
    /// </summary>
    private void Instanced(HirIf choice, Action<HirBlock> each, Action test)
    {
        var then = State.Runs(choice.Then);
        if (then && (choice.Otherwise is not { } other || State.Runs(other)))
        {
            test();
            return;
        }

        frame.Body.Evaluate(choice.Condition);
        if ((then ? choice.Then : choice.Otherwise) is { } taken)
        {
            each(taken);
        }
    }
}
