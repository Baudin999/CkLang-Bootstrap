using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// The compiler's half of a Floor leaf: the IR it lowers to, keyed by the checker's <see cref="FloorLeaves"/> entry.
/// A word holds what the stdlib's Int holds, so a leaf lowers at an integer type whose every value Int holds. `iadd` raises when its sum leaves that type; `slt` and `ult` answer
/// 1 or 0, and on words that hold every value of their type the two orders agree.
/// </summary>
public static class LeafLowering
{
    private const string LoweredLeaves = "This compiler lowers `Floor::iadd`, `Floor::slt` and `Floor::ult` at every integer type a word holds, which is every one but u64, so far.";

    /// <summary>The IR of each leaf this compiler lowers, keyed by the checker's entry for it.</summary>
    private static readonly IReadOnlyDictionary<FloorLeaf, Action<IrBuilder, IntegerType, IrSlot, IrSlot, IrSlot>> Lowerings =
        new Dictionary<FloorLeaf, Action<IrBuilder, IntegerType, IrSlot, IrSlot, IrSlot>>
        {
            [FloorLeaves.Add] = Add,
            [FloorLeaves.SignedLess] = Less,
            [FloorLeaves.UnsignedLess] = Less,
        };

    public static IrSlot Lower(IrBuilder builder, BinaryExpression binary, ResolvedOperator resolved, IrSlot left, IrSlot right)
    {
        if (resolved.At is not IntegerType at || !builder.WordType.HoldsAll(at) || !Lowerings.TryGetValue(resolved.Leaf, out var lower))
        {
            throw Unlowered(binary, resolved);
        }

        var target = builder.NewWord();
        lower(builder, at, target, left, right);
        return target;
    }

    /// <summary>The sum of two words, which raises when it leaves the type the leaf works at.</summary>
    private static void Add(IrBuilder builder, IntegerType at, IrSlot target, IrSlot left, IrSlot right)
    {
        builder.Emit(new IrAdd(target, left, right));
        if (!at.HoldsAll(builder.WordType))
        {
            builder.Narrow(target, at);
        }
    }

    private static void Less(IrBuilder builder, IntegerType at, IrSlot target, IrSlot left, IrSlot right) =>
        builder.Emit(new IrLess(target, left, right));

    private static DiagnosticException Unlowered(BinaryExpression binary, ResolvedOperator resolved) =>
        new(binary.File, binary.Operator.Span,
            $"`{binary.Operator.Text}` reaches `Floor::{resolved.Leaf}` at {resolved.At}, which does not lower to native code yet",
            LoweredLeaves);
}
