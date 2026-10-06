using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// The compiler's half of a Floor leaf: the IR it lowers to. A word holds 64 signed bits, so a leaf lowers at an
/// integer type whose every value a word holds. `iadd` raises when its sum leaves that type; `slt` and `ult` answer
/// 1 or 0, and on words that hold every value of their type the two orders agree.
/// </summary>
public static class LeafLowering
{
    private const string LoweredLeaves = "This compiler lowers `Floor::iadd`, `Floor::slt` and `Floor::ult` at every integer type a word holds, which is every one but u64, so far.";

    public static IrSlot Lower(IrBuilder builder, BinaryExpression binary, ResolvedOperator resolved, IrSlot left, IrSlot right)
    {
        if (resolved.At is not IntegerType at || at.Max > long.MaxValue)
        {
            throw Unlowered(binary, resolved);
        }

        var target = builder.NewWord();
        if (resolved.Leaf == FloorLeaves.Add)
        {
            builder.Emit(new IrAdd(target, left, right));
            if (at.Min > long.MinValue || at.Max < long.MaxValue)
            {
                builder.Emit(IrNarrowing.To(target, at));
            }
        }
        else if (resolved.Leaf is FloorLeaves.SignedLess or FloorLeaves.UnsignedLess)
        {
            builder.Emit(new IrLess(target, left, right));
        }
        else
        {
            throw Unlowered(binary, resolved);
        }

        return target;
    }

    private static DiagnosticException Unlowered(BinaryExpression binary, ResolvedOperator resolved) =>
        new(binary.File, binary.Operator.Span,
            $"`{binary.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
            LoweredLeaves);
}
