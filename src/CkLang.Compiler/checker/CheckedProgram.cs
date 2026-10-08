using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on: the tables it fills as it reads, one per fact it settles, which every later phase reads
/// in place of reading the source again.
/// </summary>
public sealed record CheckedProgram(
    RecordSet Records,
    IReadOnlyList<CheckedLocal> Locals,
    NodeTable<Expression, CkType> Types,
    NodeTable<Node, CkType> Stored,
    NodeTable<FnDecl, CkType> Results,
    NodeTable<OperatorExpression, ResolvedOperator> Operators,
    NodeTable<NameExpression, Node> Names,
    NodeTable<Node, FnDecl> Owners,
    NodeTable<Node, CheckedRecord> Variants,
    NodeTable<MatchPattern, TypeGuard> Narrower,
    TraitRoster Roster,
    CallGraph Calls,
    KnownValues Known,
    NodeTable<StringExpression, byte[]> Strings,
    NodeTable<Node, Int128> Bounds,
    NodeTable<WithMutStatement, ListExpression> Appends,
    NodeTable<CallExpression, Expression> Lengths,
    IntegerType Int,
    CkType Bool)
{
    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order.</summary>
    public IReadOnlyList<Expression> Arguments(CallExpression call) => Calls.Arguments(call);

    /// <summary>
    /// The one dead-arm rule. Whether the subject of <paramref name="match"/> is known, with the first arm whose pattern
    /// <see cref="Holds"/> in <paramref name="taken"/>. Every other arm is dead: the checker counts no call site in it,
    /// flow counts no read, and lowering emits nothing for it, not even a test. The match is exhaustive, so a known
    /// subject always takes an arm.
    /// </summary>
    public bool Picks(MatchExpression match, out MatchArm? taken, CkType? member = null)
    {
        // Whether a pattern holds is unknown for every pattern or for none: it is the subject that is unknown.
        taken = Holds(match.Arms[0].Pattern, match.Subject, member) is null ? null
            : match.Arms.First(arm => Holds(arm.Pattern, match.Subject, member) == true);
        return taken is not null;
    }

    /// <summary>
    /// The one dead-branch rule. Whether the condition of <paramref name="choice"/> is known, with the branch it takes,
    /// null for none, in <paramref name="taken"/>: an `is` test that <see cref="Decides"/>, or a number
    /// <see cref="Known"/> knows. In a specialisation <paramref name="typeOf"/> answers each expression's concrete type.
    /// The other branch is dead, as a dead arm is. An `if` and a comprehension's filter both choose by it.
    /// </summary>
    public bool Picks(Choice choice, out Block? taken, Func<Expression, CkType>? typeOf = null)
    {
        if (Test(choice) is { } test && Decides(test, typeOf?.Invoke(test.Subject)) is { } holds)
        {
            taken = holds ? choice.Then : choice.Otherwise;
            return true;
        }

        return Known.Picks(choice, out taken);
    }

    /// <summary>Whether <paramref name="test"/> holds, as its pattern <see cref="Holds"/> as an arm; null when that is unknown.</summary>
    public bool? Decides(IsExpression test, CkType? member) =>
        Holds(test.Pattern, test.Subject, member) is { } holds ? holds != test.Negated : null;

    /// <summary>
    /// Whether <paramref name="pattern"/>, an arm's or an `is` test's, matches <paramref name="subject"/>, or null when
    /// the subject is not known: a variant built where the subject is written or in the `let` without `mut` it reads,
    /// or a number <see cref="Known"/> knows. A guarded type parameter is known only in a specialisation, where it is
    /// <paramref name="member"/>: a pattern holds whose <see cref="Narrower"/> guard admits it. A binding of the whole
    /// value and `_` match every subject.
    /// </summary>
    public bool? Holds(MatchPattern pattern, Expression subject, CkType? member)
    {
        if (TypeParameter.Testing(Types.Of(subject)) is not null)
        {
            return member is null ? null : !Narrower.Has(pattern) || Narrower.Of(pattern).Admits(member, Roster);
        }

        var variant = Variant(subject);
        var value = variant is null ? subject.Accept(Known) : null;
        return variant is null && value is null ? null
            : Variants.Has(pattern) ? Variants.Of(pattern) == variant
            : pattern.Literal is not { } literal || Known.Literals.Of(literal) == value;
    }

    /// <summary>
    /// The type test the condition of <paramref name="choice"/> is inside its parentheses, as `s is P` in
    /// `if (s is P) { … }`, which narrows each branch; else null.
    /// </summary>
    public static IsExpression? Test(Choice choice) => ExpectedLiterals.Unwrap(choice.Condition) as IsExpression;

    /// <summary>The case <paramref name="pattern"/> names, a variant or a type, as the cases of its subject name it; null when it names none.</summary>
    public object? Case(MatchPattern pattern) => Variants.Has(pattern) ? Variants.Of(pattern).Declaration.Name.Text : Member(pattern);

    /// <summary>The one type <paramref name="pattern"/> names of a type parameter, a member of its guard or an instance of the bare `List`; else null.</summary>
    public CkType? Member(MatchPattern pattern) => Narrower.Has(pattern) && Narrower.Of(pattern) is UnionGuard { Members: [var member] } ? member : null;

    /// <summary>The variant <paramref name="subject"/> is known to be, built there or by the `let` without `mut` it reads.</summary>
    private CheckedRecord? Variant(Expression subject)
    {
        var bare = ExpectedLiterals.Unwrap(subject);
        return Variants.Has(bare) ? Variants.Of(bare) : Binding.Of(bare, Names.Of).Held is { } held ? Variant(held) : null;
    }
}
