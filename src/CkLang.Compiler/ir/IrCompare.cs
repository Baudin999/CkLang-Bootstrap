using CkLang.Compiler.Checker;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Ir;

/// <summary>Whether a comparison leaf of Floor holds of two words: the test a branch takes.</summary>
public sealed record IrCompare(FloorLeaf Leaf, IrOperand Left, IrOperand Right);
