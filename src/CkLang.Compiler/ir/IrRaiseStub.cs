using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Ir;

/// <summary>
/// The code a raise of <see cref="Kind"/> that nothing traps goes on at, from any frame at any depth: it aligns the
/// stack to <see cref="IrTarget.StackAlignment"/> for its call into the crt's `ck_syscall`, which makes Linux's
/// exit_group, <see cref="IrTarget.ExitGroupCall"/>, with <see cref="Status"/>, so the process ends there.
/// </summary>
public sealed record IrRaiseStub(RaiseKind Kind, int Status);
