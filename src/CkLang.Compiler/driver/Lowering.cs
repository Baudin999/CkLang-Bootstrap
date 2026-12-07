using CkLang.Compiler.Ir;
using CkLang.Compiler.Mir;
using CkLang.Compiler.ToMir;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The program as the machine holds it: <see cref="Mir"/>, the MIR once every pass and the proofs have run; the
/// <see cref="Types"/> its types take their ids from; and <see cref="Lir"/>, lowered from it, function i of it from
/// function i of the MIR. A binary is emitted from it, and `ckc memory` reports it.
/// </summary>
public sealed record Lowering(TypeTableBuilder Types, MirProgram Mir, IrProgram Lir);
