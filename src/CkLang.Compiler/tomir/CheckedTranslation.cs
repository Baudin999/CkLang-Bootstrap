using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// `T::checked(e)`, written at a value of `T or IntegerBound`. e runs left to right as any value of T does, and each
/// claim of its arithmetic, when it fails, goes on at the block of the error it would raise, made the first time a claim
/// needs it, so the first claim that fails decides. Where e's value is held, it is written as the T side; each block of
/// an error writes its variant of IntegerBound as the other side. All of them go on at one join.
/// </summary>
public sealed class CheckedTranslation(IStoredTranslation stored)
{
    private Frame Frame => stored.Frame;

    /// <summary>
    /// <paramref name="call"/>, which answers as <paramref name="arithmetic"/> says, written at <paramref name="at"/>.
    /// </summary>
    public void Into(HirCall call, CheckedArithmetic arithmetic, MirPlace at)
    {
        var builder = Frame.Builder;
        var answers = new List<(RaiseKind Kind, MirBlockId Block)>();
        var value = Frame.Answers.Checking(kind => Answer(answers, kind), () => Frame.Body.Converted(call.Arguments[0], arithmetic.Type));
        stored.Put(arithmetic.Type, stored.Data.Sided(at, arithmetic.Answer, arithmetic.Type), value);
        var join = builder.NewBlock();
        builder.Seal(new MirGoto(join));
        foreach (var (kind, block) in answers)
        {
            builder.Start(block);
            var bound = stored.Data.Sided(at, arithmetic.Answer, arithmetic.Bound);
            stored.Data.Tagged(bound, arithmetic.Cases[kind]);
            builder.Seal(new MirGoto(join));
        }

        builder.Start(join);
    }

    /// <summary>
    /// The block that answers a failed claim of <paramref name="kind"/>, among <paramref name="answers"/>, or a new one
    /// when none does yet.
    /// </summary>
    private MirBlockId Answer(List<(RaiseKind Kind, MirBlockId Block)> answers, RaiseKind kind)
    {
        foreach (var answer in answers)
        {
            if (answer.Kind == kind)
            {
                return answer.Block;
            }
        }

        var block = Frame.Builder.NewBlock();
        answers.Add((kind, block));
        return block;
    }
}
