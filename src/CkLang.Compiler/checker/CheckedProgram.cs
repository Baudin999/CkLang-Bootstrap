using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>What the checker hands on: every record and every local, each in source order, and every expression's type.</summary>
public sealed record CheckedProgram(RecordSet Records, IReadOnlyList<CheckedLocal> Locals, ExpressionTypes Types)
{
    /// <summary>The type a `let` stores.</summary>
    public CkType TypeOf(LetStatement let) =>
        Locals.FirstOrDefault(local => ReferenceEquals(local.Declaration, let))?.Type
        ?? throw new InvalidOperationException($"the checker settled no type for `let {let.Name.Text}`");
}
