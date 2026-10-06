using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;

namespace CkLang.Compiler.Lowering;

/// <summary>The run-time check that a word holds a value of an integer type, bounded by what a word can hold.</summary>
public static class IrNarrowing
{
    public static IrNarrow To(IrSlot word, IntegerType type) =>
        new(word, type.Min < long.MinValue ? long.MinValue : (long)type.Min, type.Max > long.MaxValue ? long.MaxValue : (long)type.Max);
}
