using CkLang.Compiler.Ir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The program as the machine holds it: <see cref="Lir"/>, lowered from the MIR once every pass and the proofs have
/// run, and the <see cref="Types"/> its types take their ids from. A binary is emitted from it, and `ckc memory`
/// reports it.
/// </summary>
public sealed record Lowering(TypeTableBuilder Types, IrProgram Lir);
