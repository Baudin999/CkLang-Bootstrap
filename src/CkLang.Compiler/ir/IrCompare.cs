using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>Whether a comparison of Floor holds of two words: the test a branch takes.</summary>
public sealed record IrCompare(FloorOperation Operation, IrOperand Left, IrOperand Right);
