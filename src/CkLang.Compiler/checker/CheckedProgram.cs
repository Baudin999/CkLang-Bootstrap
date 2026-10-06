using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on: every record and every local, each in source order, every expression's type, the type
/// every local stores by its declaration, a `let` or a parameter, the type every function returns, the leaf every
/// operator reached, the declaration every name refers to, the function every call reaches, what it knows of each
/// value, every string literal's bytes, every loop's iteration bound, and `Int`, the stdlib's type an integer literal
/// takes and a machine word holds. The checker fills its tables as it reads.
/// </summary>
public sealed record CheckedProgram(
    RecordSet Records,
    IReadOnlyList<CheckedLocal> Locals,
    NodeTable<Expression, CkType> Types,
    NodeTable<Node, CkType> Stored,
    NodeTable<FnDecl, CkType> Results,
    NodeTable<BinaryExpression, ResolvedOperator> Operators,
    NodeTable<NameExpression, Node> Names,
    NodeTable<CallExpression, FnDecl> Calls,
    KnownValues Known,
    NodeTable<StringExpression, byte[]> Strings,
    NodeTable<WhileStatement, Int128> Bounds,
    IntegerType Int);
