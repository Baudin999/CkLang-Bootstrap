using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on: every record and every local, each in source order, every expression's type, the type
/// every local stores by its declaration, a `let`, a parameter or a loop variable, the type every function returns,
/// the leaf every operator reached, the declaration every name refers to, the variant every expression that builds one
/// builds, the call graph, what it knows of each value,
/// every string literal's bytes, the iteration bound of every `while` and every `for` clause, the elements of every
/// append, the parameter of type `Fn` every call to one applies, `Int`, the stdlib's type an integer literal takes and a
/// machine word holds, and `Bool`, the type a condition takes. The checker fills its
/// tables as it reads.
/// </summary>
public sealed record CheckedProgram(
    RecordSet Records,
    IReadOnlyList<CheckedLocal> Locals,
    NodeTable<Expression, CkType> Types,
    NodeTable<Node, CkType> Stored,
    NodeTable<FnDecl, CkType> Results,
    NodeTable<BinaryExpression, ResolvedOperator> Operators,
    NodeTable<NameExpression, Node> Names,
    NodeTable<Expression, CheckedRecord> Variants,
    CallGraph Calls,
    KnownValues Known,
    NodeTable<StringExpression, byte[]> Strings,
    NodeTable<Node, Int128> Bounds,
    NodeTable<WithMutStatement, ListExpression> Appends,
    NodeTable<CallExpression, Parameter> Applied,
    IntegerType Int,
    CkType Bool)
{
    /// <summary>The function <paramref name="call"/> reaches, which the call graph notes with the call.</summary>
    public FnDecl Callee(CallExpression call) => Calls.Site(call).Callee;

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order.</summary>
    public IReadOnlyList<Expression> Arguments(CallExpression call) => Calls.Site(call).Arguments;
}
