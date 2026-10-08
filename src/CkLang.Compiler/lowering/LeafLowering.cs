using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// The compiler's half of a Floor leaf: one <see cref="IrLeaf"/> carrying the checker's <see cref="FloorLeaves"/> entry.
/// A word holds what the stdlib's Int holds, so a leaf lowers at an integer type whose every value Int holds, and at
/// Bool as the integer Floor.ckh declares it. A word holds every value of such a type, so only a sum, difference, product or
/// signed quotient can leave a narrower type, and only those are narrowed back, raising when they do not fit.
/// </summary>
public static class LeafLowering
{
    private const string LoweredLeaves = "This compiler lowers the integer leaves of Floor.ckh at Bool and at every integer type a word holds, which is every one but u64, so far.";

    private static readonly IReadOnlySet<FloorLeaf> Bounded =
        new HashSet<FloorLeaf> { FloorLeaves.Add, FloorLeaves.Subtract, FloorLeaves.Multiply, FloorLeaves.SignedDivide };

    public static IrSlot Lower(IrBuilder builder, OperatorExpression application, ResolvedOperator resolved, IReadOnlyList<IrSlot> arguments)
    {
        if (resolved.Integer is not { } at || !builder.WordType.HoldsAll(at) || !FloorLeaves.Lowers(resolved.Leaf)
            || arguments is not [var left, var right])
        {
            throw Unlowered(application, resolved);
        }

        var target = builder.NewWord();
        builder.Emit(new IrLeaf(resolved.Leaf, at, target, left, right));
        if (Bounded.Contains(resolved.Leaf) && !at.HoldsAll(builder.WordType))
        {
            builder.Narrow(target, at);
        }

        return target;
    }

    private static DiagnosticException Unlowered(OperatorExpression application, ResolvedOperator resolved) =>
        new(application.File, application.Operator.Span,
            $"`{application.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
            LoweredLeaves);
}
