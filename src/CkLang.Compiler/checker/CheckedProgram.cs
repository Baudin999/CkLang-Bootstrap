using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on: every record and every local, each in source order, every expression's type, the type
/// every local stores by its declaration, a `let`, a parameter or a loop variable, the type every function returns,
/// the leaf every operator reached, the declaration every name refers to, the function every local declaration and
/// every lambda is written in, the variant every expression that builds one
/// builds and every match pattern that names one names, the member every arm of a type match tests, the call graph, what it knows of each value,
/// every string literal's bytes, the iteration bound of every `while` and every `for` clause, the elements of every
/// append, `Int`, the stdlib's type an integer literal takes and a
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
    NodeTable<MatchPattern, CkType> Tested,
    CallGraph Calls,
    KnownValues Known,
    NodeTable<StringExpression, byte[]> Strings,
    NodeTable<Node, Int128> Bounds,
    NodeTable<WithMutStatement, ListExpression> Appends,
    IntegerType Int,
    CkType Bool)
{
    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order.</summary>
    public IReadOnlyList<Expression> Arguments(CallExpression call) => Calls.Arguments(call);

    /// <summary>
    /// The one dead-arm rule, the twin of <see cref="KnownValues.Picks"/>. Whether the subject of
    /// <paramref name="match"/> is known, a number <see cref="Known"/> knows or a variant built where the subject is
    /// written or in the `let` without `mut` it reads, with the first arm that matches it in <paramref name="taken"/>.
    /// A match on a guarded type parameter is known only in a specialisation, where its subject is the member
    /// <paramref name="subject"/>, and takes the first arm that tests that member, or `_`.
    /// Every other arm is dead: the checker counts no call site in it, flow counts no read, and lowering emits nothing
    /// for it, not even a test. The match is exhaustive, so a known subject always takes an arm.
    /// </summary>
    public bool Picks(MatchExpression match, out MatchArm? taken, CkType? subject = null)
    {
        if (TypeParameter.Guarding(Types.Of(match.Subject)) is not null)
        {
            taken = subject is null ? null : match.Arms.First(arm => !Tested.Has(arm.Pattern) || Tested.Of(arm.Pattern) == subject);
            return taken is not null;
        }

        var variant = Variant(match.Subject);
        var value = variant is null ? match.Subject.Accept(Known) : null;
        taken = variant is null && value is null ? null : match.Arms.First(arm =>
            Variants.Has(arm.Pattern) ? Variants.Of(arm.Pattern) == variant
            : arm.Pattern.Literal is not { } literal || Known.Literals.Of(literal) == value);
        return taken is not null;
    }

    /// <summary>
    /// The dead-branch rule of <see cref="KnownValues.Picks"/> in a specialisation, where <paramref name="typeOf"/>
    /// answers each expression's concrete type: an `if` whose condition tests a guarded type parameter takes the branch
    /// its test decides, and every other choice is decided as <see cref="KnownValues.Picks"/> decides it.
    /// </summary>
    public bool Picks(Choice choice, out Block? taken, Func<Expression, CkType> typeOf)
    {
        if (choice.Test is { } test && Decides(test, typeOf) is { } holds)
        {
            taken = holds ? choice.Then : choice.Otherwise;
            return true;
        }

        return Known.Picks(choice, out taken);
    }

    /// <summary>
    /// Whether <paramref name="test"/> holds when its subject is a guarded type parameter, which each specialisation
    /// decides at compile time by the subject's concrete type, as <paramref name="typeOf"/> answers it. Null for a test
    /// of a data value, which runs at run time like a match arm's.
    /// </summary>
    public bool? Decides(IsExpression test, Func<Expression, CkType> typeOf) =>
        TypeParameter.Guarding(Types.Of(test.Subject)) is null ? null : (Tested.Of(test.Pattern) == typeOf(test.Subject)) != test.Negated;

    /// <summary>The case <paramref name="pattern"/> names, a variant or a member, as the cases of its subject name it.</summary>
    public string Case(MatchPattern pattern) => Variants.Has(pattern) ? Variants.Of(pattern).Declaration.Name.Text : Tested.Of(pattern).ToString();

    /// <summary>The variant <paramref name="subject"/> is known to be, built there or by the `let` without `mut` it reads.</summary>
    private CheckedRecord? Variant(Expression subject)
    {
        var bare = ExpectedLiterals.Unwrap(subject);
        return Variants.Has(bare) ? Variants.Of(bare) : Binding.Of(bare, Names.Of).Held is { } held ? Variant(held) : null;
    }
}
