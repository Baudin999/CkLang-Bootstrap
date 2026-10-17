using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// A `match` as the arm its subject takes, or as one test per arm but the last, each going on to its arm or to the next
/// test, and every arm going on to one join. The checker proves every match complete and refuses an arm after one that
/// binds every value, so the last arm runs untested where every test before it failed. A subject the checker knows takes
/// its arm here, and every other arm translates to nothing. The subject is evaluated once, before any test.
/// </summary>
public sealed class MatchTranslation(FunctionState state)
{
    private MirFunctionBuilder Builder => state.Builder;

    /// <summary>Runs the arm of <paramref name="match"/> its subject takes, handing its body to <paramref name="each"/>.</summary>
    public void Match(HirMatch match, Action<HirBlock> each)
    {
        var subject = Subject(match.Subject);
        if (state.Program.Picks(match, out var taken))
        {
            Arm(taken!, subject, each);
            return;
        }

        var join = Builder.NewBlock();
        foreach (var arm in match.Arms.SkipLast(1))
        {
            var then = Builder.NewBlock();
            var next = Builder.NewBlock();
            Builder.Seal(new MirBranch(Test(arm.Pattern, subject), then, next));
            Builder.Arm(then, join, () => Arm(arm, subject, each));
            Builder.Start(next);
        }

        Arm(match.Arms[^1], subject, each);
        Builder.Seal(new MirGoto(join));
        Builder.Start(join);
    }

    /// <summary>The subject's value, a word. A subject stored in bytes does not lower yet.</summary>
    private MatchSubject Subject(HirExpression subject)
    {
        var type = state.Program.TypeOf(subject);
        return state.Layouts.IsScalar(type) ? new(state.Body.Translate(subject), type) : throw NotLowered.At(subject);
    }

    /// <summary>The arm's bindings, then its body. An arm with a `where` tests a type parameter, which does not lower yet.</summary>
    private void Arm(HirMatchArm arm, MatchSubject subject, Action<HirBlock> each)
    {
        if (arm.Where is { } where)
        {
            throw NotLowered.At(where.Span);
        }

        Bind(arm.Pattern, subject);
        each(arm.Body);
    }

    /// <summary>Whether <paramref name="pattern"/> holds of the subject, a Bool in a temporary: a number its literal.</summary>
    private MirOperand Test(HirPattern pattern, MatchSubject subject)
    {
        if (pattern is not HirLiteralPattern literal)
        {
            throw NotLowered.At(pattern.Span);
        }

        var compared = new MirLeaf(FloorOperation.Equal, state.Layouts.Stored(subject.Type),
            [subject.Value, FunctionState.Constant(literal.Literal.Known)]);
        return state.Temporary(pattern.Span, state.Program.Bool, compared);
    }

    /// <summary>The names <paramref name="pattern"/> binds: `n: Int` the subject's value in a word of its own.</summary>
    private void Bind(HirPattern pattern, MatchSubject subject)
    {
        if (pattern is HirBindingPattern binding)
        {
            state.Assign(state.Bind(binding, binding.Span, binding.Name.Text, subject.Type), subject.Value);
        }
        else if (pattern is not (HirLiteralPattern or HirDiscardPattern))
        {
            throw NotLowered.At(pattern.Span);
        }
    }

    private sealed record MatchSubject(MirOperand Value, CkType Type);
}
