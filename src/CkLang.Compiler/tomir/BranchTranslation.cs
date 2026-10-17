using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.ToMir;

/// <summary>An `if` as the branch its condition takes, or as a chain of one test.</summary>
public sealed class BranchTranslation(FunctionState state)
{
    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>. A
    /// condition the checker knows takes its branch here, as an `is` test of a type parameter does in an instance, and
    /// the other branch translates to nothing; a decided `is`
    /// test's subject still does its work. Any other condition is a chain of one test, whose last arm is the `else` or
    /// nothing.
    /// </summary>
    public void Branch(HirIf choice, Action<HirBlock> each)
    {
        if (state.Program.Picks(choice, out var taken, out var decided, state.TypeOf))
        {
            if (decided is not null)
            {
                state.Body.Evaluate(decided.Subject);
            }

            if (taken is not null)
            {
                each(taken);
            }

            return;
        }

        state.Builder.Chain([choice], test => state.Body.Translate(test.Condition), test => each(test.Then),
            () =>
            {
                if (choice.Otherwise is { } block)
                {
                    each(block);
                }
            });
    }
}
