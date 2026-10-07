using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on: every record and every local, each in source order, every expression's type, the type
/// every local stores by its declaration, a `let`, a parameter or a loop variable, the type every function returns,
/// the leaf every operator reached, the declaration every name refers to, the function every local declaration and
/// every lambda is written in, the variant every expression that builds one
/// builds and every match pattern that names one names, the call graph, what it knows of each value,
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
    NodeTable<Node, FnDecl> Owners,
    NodeTable<Node, CheckedRecord> Variants,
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

    /// <summary>
    /// The one dead-arm rule, the twin of <see cref="KnownValues.Picks"/>. Whether the subject of
    /// <paramref name="match"/> is known, a number <see cref="Known"/> knows or a variant built where the subject is
    /// written or in the `let` without `mut` it reads, with the first arm that matches it in <paramref name="taken"/>.
    /// Every other arm is dead: the checker counts no call site in it, flow counts no read, and lowering emits nothing
    /// for it. The match is exhaustive, so a known subject always takes an arm.
    /// </summary>
    public bool Picks(MatchExpression match, out MatchArm? taken)
    {
        var variant = Variant(match.Subject);
        var value = variant is null ? match.Subject.Accept(Known) : null;
        taken = variant is null && value is null ? null : match.Arms.First(arm =>
            Variants.Has(arm.Pattern) ? Variants.Of(arm.Pattern) == variant
            : arm.Pattern.Literal is not { } literal || Known.Literals.Of(literal) == value);
        return taken is not null;
    }

    /// <summary>The variant <paramref name="subject"/> is known to be, built there or by the `let` without `mut` it reads.</summary>
    private CheckedRecord? Variant(Expression subject) =>
        Variants.Has(subject) ? Variants.Of(subject)
        : subject is ParenExpression paren ? Variant(paren.Inner)
        : subject is NameExpression name && Names.Of(name) is LetStatement { Mut: null } let ? Variant(let.Value) : null;
}
