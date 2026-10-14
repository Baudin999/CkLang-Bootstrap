using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// The compiler's half of a Floor leaf: one <see cref="IrLeaf"/> carrying the checker's <see cref="FloorLeaves"/> entry.
/// A word holds what the stdlib's Int holds, so a leaf lowers at an integer type whose every value Int holds, and at
/// Bool as the integer Floor.ckh declares it. A word holds every value of such a type, so only a sum, difference, product,
/// signed quotient or negation can leave a narrower type, and only those are narrowed back, raising when they do not fit.
/// </summary>
public static class LeafLowering
{
    private const string LoweredLeaves = "This compiler lowers the integer leaves of Floor.ckh at Bool and at every integer type a word holds, which is every one but u64, so far.";

    private static readonly IReadOnlySet<FloorLeaf> Bounded =
        new HashSet<FloorLeaf> { FloorLeaves.Add, FloorLeaves.Subtract, FloorLeaves.Multiply, FloorLeaves.SignedDivide, FloorLeaves.Negate };

    /// <summary>
    /// The leaf over its words, written into <paramref name="into"/> when it is given and the leaf narrows nothing, so
    /// a word never holds a value its type does not; else into a new word. Answers the slot written.
    /// </summary>
    public static IrSlot Lower(IrBuilder builder, HirApply application, ResolvedOperator resolved,
        IReadOnlyList<IrOperand> arguments, IrSlot? into)
    {
        var at = Lowerable(builder, application, resolved, arguments);
        var narrows = Bounded.Contains(resolved.Leaf) && !at.HoldsAll(builder.WordType);
        var target = into is { } slot && !narrows ? slot : builder.NewWord();
        builder.Emit(new IrLeaf(resolved.Leaf, at, target, arguments));
        if (narrows)
        {
            builder.Narrow(new IrOperand.InSlot(target), at);
        }

        return target;
    }

    /// <summary>A comparison leaf over its words as the test of a branch, which writes no word.</summary>
    public static IrCompare Compare(IrBuilder builder, HirApply application, ResolvedOperator resolved,
        IReadOnlyList<IrOperand> arguments)
    {
        Lowerable(builder, application, resolved, arguments);
        return new IrCompare(resolved.Leaf, arguments[0], arguments[1]);
    }

    /// <summary>The integer type the leaf lowers at, over as many words as it takes.</summary>
    private static IntegerType Lowerable(IrBuilder builder, HirApply application, ResolvedOperator resolved,
        IReadOnlyList<IrOperand> arguments) =>
        resolved.Integer is { } at && builder.WordType.HoldsAll(at) && FloorLeaves.Lowers(resolved.Leaf)
        && arguments.Count == resolved.Leaf.Arity
            ? at
            : throw Unlowered(application, resolved);

    private static DiagnosticException Unlowered(HirApply application, ResolvedOperator resolved) =>
        new(application.Span.File, application.Operator.Span,
            $"`{application.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
            LoweredLeaves);
}
