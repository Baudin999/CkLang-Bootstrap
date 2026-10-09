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
    NodeTable<Node, TypeGuard> Narrower,
    NodeTable<WhereClause, TypeTest> Tests,
    TraitRoster Roster,
    CallGraph Calls,
    KnownValues Known,
    NodeTable<StringExpression, byte[]> Strings,
    NodeTable<Node, Int128> Bounds,
    NodeTable<WithMutStatement, ListExpression> Appends,
    NodeTable<CallExpression, Expression> Lengths,
    NodeTable<FieldExpression, CheckedRecord> Through,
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
    public bool Picks(MatchExpression match, out MatchArm? taken, CkType? member = null, Func<CkType, CkType>? concrete = null)
    {
        taken = null;

        // Whether a pattern holds is unknown for every pattern or for none: it is the subject that is unknown.
        if (Holds(match.Arms[0].Pattern, match.Subject, member) is null)
        {
            return false;
        }

        foreach (var arm in match.Arms.Where(arm => Holds(arm.Pattern, match.Subject, member) == true))
        {
            if (Lives(arm, concrete) is not { } lives)
            {
                return false;
            }

            if (lives)
            {
                taken = arm;
                return true;
            }
        }

        throw new InvalidOperationException("a known subject matched no arm, though the arms without a `where` cover it");
    }

    /// <summary>
    /// Whether <paramref name="arm"/> may run: always without a `where`, and with one where its test holds of the type
    /// <paramref name="concrete"/> makes of the type parameter it tests; null where only a specialisation decides it.
    /// An arm whose test fails is dead, as an arm a known subject never takes.
    /// </summary>
    public bool? Lives(MatchArm arm, Func<CkType, CkType>? concrete)
    {
        if (arm.Where is not { } where)
        {
            return true;
        }

        return concrete?.Invoke(Tests.Of(where).Parameter) is { } tested and not TypeParameter ? Admits(where, tested) : null;
    }

    /// <summary>
    /// The one rule that decides a type test in a specialisation: whether <paramref name="member"/>, the concrete type
    /// the test's subject is there, is a type the narrower guard of <paramref name="test"/>, a pattern or a `where`,
    /// admits. A test without one, `_`, holds of every type.
    /// </summary>
    public bool Admits(Node test, CkType member) => !Narrower.Has(test) || Narrower.Of(test).Admits(member, Roster);

    /// <summary>
    /// The one dead-branch rule. Whether the condition of <paramref name="choice"/> is known, with the branch it takes,
    /// null for none, in <paramref name="taken"/>: an `is` test that <see cref="Decides"/>, or a number
    /// <see cref="Known"/> knows. In a specialisation <paramref name="typeOf"/> answers each expression's concrete type.
    /// The other branch is dead, as a dead arm is. An `if` and a comprehension's filter both choose by it.
    /// </summary>
    public bool Picks(Choice choice, out Block? taken, Func<Expression, CkType>? typeOf = null) =>
        Picks(choice, out taken, out _, typeOf);

    /// <summary>
    /// <see cref="Picks(Choice, out Block?, Func{Expression, CkType}?)"/>, with the `is` test that decided it in
    /// <paramref name="decided"/>, null when a known number did. A decided test's subject still does its work, as a
    /// known match's subject does: flow counts its reads, and lowering lowers it.
    /// </summary>
    public bool Picks(Choice choice, out Block? taken, out IsExpression? decided, Func<Expression, CkType>? typeOf = null)
    {
        decided = Test(choice);
        if (decided is not null && Decides(decided, typeOf?.Invoke(decided.Subject)) is { } holds)
        {
            taken = holds ? choice.Then : choice.Otherwise;
            return true;
        }

        decided = null;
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
            return member is null ? null : Admits(pattern, member);
        }

        var variant = Variant(subject);
        var value = variant is null ? subject.Accept(Known) : null;
        return variant is null && value is null ? null
            : Variants.Has(pattern) ? Variants.Of(pattern) == variant
            : pattern.Literal is not { } literal || Known.Literals.Of(literal) == value;
    }

    /// <summary>
    /// The type test the condition of <paramref name="choice"/> is inside its parentheses, as `s is P` in
    /// `if (s is P) { … }`, which decides the choice when the compiler knows whether it holds; else null.
    /// <see cref="Facts"/> narrows the branches.
    /// </summary>
    private static IsExpression? Test(Choice choice) => ExpectedLiterals.Unwrap(choice.Condition) as IsExpression;

    /// <summary>
    /// The type tests <paramref name="condition"/> proves where it <paramref name="holds"/>, or where it fails, each
    /// with whether it holds there. A type test proves itself. A written operator's `if`, as `a &amp;&amp; b`, proves
    /// what its condition and its branch's tail prove when only one branch can answer so: `a &amp;&amp; b` holding
    /// proves `a` and `b` hold, and `a || b` failing proves both fail. Anything else proves nothing.
    /// </summary>
    public static IEnumerable<(IsExpression Test, bool Holds)> Facts(Expression condition, bool holds) =>
        ExpectedLiterals.Unwrap(condition) is var bare && bare is IsExpression test ? [(test, holds)]
        : OperatorExpression.WrittenOf(bare) is { } written ? Proven(written, holds)
        : [];

    /// <summary>What a written operator's `if` proves where it answers <paramref name="holds"/>; see <see cref="Facts"/>.</summary>
    private static IEnumerable<(IsExpression Test, bool Holds)> Proven(Choice written, bool holds)
    {
        var (then, otherwise) = (written.Then.Tail!, written.Otherwise!.Tail!);
        return BoolExpression.Literal(then)?.Value == !holds ? [.. Facts(written.Condition, false), .. Facts(otherwise, holds)]
            : BoolExpression.Literal(otherwise)?.Value == !holds ? [.. Facts(written.Condition, true), .. Facts(then, holds)]
            : [];
    }

    /// <summary>
    /// Whether <paramref name="earlier"/> matches every subject <paramref name="later"/> matches: it is `_` or binds the
    /// whole value, or it names the same case. So where an arm with a `where` before <paramref name="later"/> runs, its
    /// test failed wherever <paramref name="later"/> runs.
    /// </summary>
    public bool Covers(MatchPattern earlier, MatchPattern later) =>
        (!Variants.Has(earlier) && earlier.Literal is null && !Narrower.Has(earlier)) || (Case(earlier) is { } named && named.Equals(Case(later)));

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
