using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on: every record and every local, each in source order, every expression's type, the leaf
/// every operator reached, the `let` every name refers to, what it knows of each value, every string literal's bytes,
/// every loop's iteration bound, and `Int`, the stdlib's type an integer literal takes and a machine word holds.
/// </summary>
public sealed record CheckedProgram(
    RecordSet Records,
    IReadOnlyList<CheckedLocal> Locals,
    NodeTable<Expression, CkType> Types,
    NodeTable<BinaryExpression, ResolvedOperator> Operators,
    NodeTable<NameExpression, LetStatement> Names,
    KnownValues Known,
    NodeTable<StringExpression, byte[]> Strings,
    NodeTable<WhileStatement, Int128> Bounds,
    IntegerType Int)
{
    /// <summary>The type a `let` stores.</summary>
    public CkType TypeOf(LetStatement let) =>
        Locals.FirstOrDefault(local => ReferenceEquals(local.Declaration, let))?.Type
        ?? throw new InvalidOperationException($"the checker settled no type for `let {let.Name.Text}`");
}
