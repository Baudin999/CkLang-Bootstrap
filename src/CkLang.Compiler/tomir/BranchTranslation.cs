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
            test => Arm(choice, test.Then, each),
            () =>
            {
                if (choice.Otherwise is { } block)
                {
                    Arm(choice, block, each);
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
            Arm(choice, choice.Then, each);
            frame.Builder.Start(otherwise);
            Arm(choice, choice.Otherwise!, each);
        });

    /// <summary>
    /// <paramref name="block"/>, a branch of <paramref name="choice"/>, handed to <paramref name="each"/> in the open
    /// block, which starts it: marked as an arm the source writes when <paramref name="choice"/> is a written `if`, and
    /// not the `if` of a written operator, whose branches the source never writes.
    /// </summary>
    private void Arm(HirIf choice, HirBlock block, Action<HirBlock> each)
    {
        if (!choice.Operator)
        {
            frame.Builder.Arm(block.Id);
        }

        each(block);
    }

    /// <summary>
    /// The branch of <paramref name="choice"/> that is code in this instance, handed to <paramref name="each"/> after the
    /// part of the condition that still runs, when <see cref="FunctionState.Choose"/> decides one; else
    /// <paramref name="test"/>, which tests the condition. The dead branch lowers to nothing.
    /// </summary>
    private void Tested(HirIf choice, Action<HirBlock> each, Action test)
    {
        if (State.Choose(choice) is not { } known)
        {
            test();
            return;
        }

        if (known.Work is { } work)
        {
            frame.Body.Evaluate(work);
        }

        if (known.Code is { } code)
        {
            each(code);
        }
    }
}
