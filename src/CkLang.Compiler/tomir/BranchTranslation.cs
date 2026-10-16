using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>An `if` as the branch its condition takes, or as one block per branch going on to a join.</summary>
public sealed class BranchTranslation(FunctionState state)
{
    private MirFunctionBuilder Builder => state.Builder;

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>. A
    /// condition the checker knows takes its branch here, and the other branch translates to nothing; a decided `is`
    /// test's subject still does its work. Any other condition branches to one block per branch, each going on to the
    /// join.
    /// </summary>
    public void Branch(HirIf choice, Action<HirBlock> each)
    {
        if (state.Program.Picks(choice, out var taken, out var decided))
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

        var then = Builder.NewBlock();
        var join = Builder.NewBlock();
        var otherwise = choice.Otherwise is null ? join : Builder.NewBlock();
        Builder.Seal(new MirBranch(state.Body.Translate(choice.Condition), then, otherwise));
        Arm(then, join, () => each(choice.Then));
        if (choice.Otherwise is { } block)
        {
            Arm(otherwise, join, () => each(block));
        }

        Builder.Start(join);
    }

    /// <summary>The block <paramref name="start"/> runs <paramref name="body"/>, then goes on to <paramref name="join"/>.</summary>
    private void Arm(MirBlockId start, MirBlockId join, Action body)
    {
        Builder.Start(start);
        body();
        Builder.Seal(new MirGoto(join));
    }
}
