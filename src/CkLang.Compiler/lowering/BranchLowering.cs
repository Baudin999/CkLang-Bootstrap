using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers an `if`: its condition into a word, an <see cref="IrBranch"/> to one block per branch, and a jump from each
/// branch to the join. A condition the compiler knows takes its branch at compile time, and the other branch lowers to
/// nothing. A used value is written into one slot of the `if`'s type by each branch. A condition is lowered by
/// <paramref name="lower"/> and statements by <paramref name="statements"/>; its owner hands both in.
/// </summary>
public sealed class BranchLowering(IrBuilder builder, Words words, LiteralWriter literals, CheckedProgram program,
    Func<Expression, LoweredValue> lower, Action<IEnumerable<Statement>> statements)
{
    private const string ThenLabel = "if_then";
    private const string ElseLabel = "if_else";
    private const string JoinLabel = "if_join";

    /// <summary>An `if` whose value is used: each branch writes its value into one slot, which the `if` answers.</summary>
    public LoweredValue Value(IfExpression conditional)
    {
        var type = program.Types.Of(conditional);
        var result = IrPlace.Of(builder.NewSlot(type, null));
        Branch(conditional.Choice, block =>
        {
            statements(block.Statements);
            literals.WriteInto(result, type, block.Tail!);
        });
        return new LoweredValue(result, type);
    }

    /// <summary>An `if` whose value is unused.</summary>
    public void Statement(IfExpression conditional) => Branch(conditional.Choice, Valueless);

    /// <summary>A block whose value is unused, a loop body or a branch: its statements, then the `if` that may end it.</summary>
    public void Valueless(Block block)
    {
        statements(block.Statements);
        if (block.Tail is IfExpression conditional)
        {
            Statement(conditional);
        }
    }

    /// <summary>
    /// Runs the branch of <paramref name="choice"/> its condition takes, handing it to <paramref name="each"/>: an
    /// `if`, or a comprehension's filter.
    /// </summary>
    public void Branch(Choice choice, Action<Block> each)
    {
        if (program.Known.Picks(choice, out var taken))
        {
            if (taken is not null)
            {
                Take(taken, each);
            }

            return;
        }

        var start = builder.NewLabel(ThenLabel);
        var join = builder.NewLabel(JoinLabel);
        var other = choice.Otherwise is null ? join : builder.NewLabel(ElseLabel);
        builder.Seal(new IrBranch(words.AsWord(lower(choice.Condition)), start, other));
        Arm(start, choice.Then, join, each);
        if (choice.Otherwise is { } otherwise)
        {
            Arm(other, otherwise, join, each);
        }

        builder.Start(join);
    }

    private void Arm(IrLabel label, Block branch, IrLabel join, Action<Block> each)
    {
        builder.Start(label);
        Take(branch, each);
        builder.Seal(new IrJump(join));
    }

    /// <summary>A branch. The next `if` of a chain writes the value slot of the first, so a chain costs one slot.</summary>
    private void Take(Block branch, Action<Block> each)
    {
        if (branch is { Statements.Count: 0, Tail: IfExpression chained })
        {
            Branch(chained.Choice, each);
        }
        else
        {
            each(branch);
        }
    }
}
