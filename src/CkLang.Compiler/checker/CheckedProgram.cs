using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on beside the slots it writes into the HIR: every record and data type, the roster of impls,
/// the call graph, and the stdlib's `Int` and `Bool`, with the phase whose slots every later phase reads. It answers the
/// dead-arm and dead-branch rules every later phase decides by, from those slots.
/// </summary>
public sealed class CheckedProgram(HirProgram hir, HirPhase phase, RecordSet records, TraitRoster roster, IntegerType @int, CkType @bool, ErrorSink sink)
{
    public HirProgram Hir { get; } = hir;

    /// <summary>The checker's phase, whose slots it reads, and every later phase once it is sealed.</summary>
    public HirPhase Phase { get; } = phase;

    public RecordSet Records { get; } = records;

    public TraitRoster Roster { get; } = roster;

    public CallGraph Calls { get; } = new(phase, sink);

    public KnownValues Known { get; } = new(phase, sink);

    public IntegerType Int { get; } = @int;

    public CkType Bool { get; } = @bool;

    /// <summary>What the checker wrote into <paramref name="slot"/>.</summary>
    public T Read<T>(Slot<T> slot) => slot.Read(Phase);

    /// <summary>The type of <paramref name="expression"/>, whose value is used.</summary>
    public CkType TypeOf(HirExpression expression) =>
        Read(expression.Type) ?? throw new InvalidOperationException($"`{Refuse.Text(expression)}` answers no value, so it has no type");

    /// <summary>
    /// The type of the value the local <paramref name="local"/> declares holds: a parameter's, a `let`'s binding's, a
    /// loop variable's, or a pattern's or one of its values'. A local in a tree the checker refused holds
    /// <see cref="ErrorType"/>.
    /// </summary>
    public CkType StoredOf(HirNode local) =>
        local is HirValueParameter parameter ? Read(parameter.Stored)
        : local is HirLambdaParameter lambda ? Read(lambda.Stored)
        : local is HirBinding binding ? Read(binding.Stored)
        : local is HirLoopVariable variable ? Read(variable.Stored)
        : local is HirPatternValue value ? Read(value.Stored)
        : local is HirBindingPattern typed ? Read(typed.Stored)
        : local is HirDiscardPattern discard ? Read(discard.Stored)
        : throw new InvalidOperationException($"`{local}` declares no local, so it stores no type");

    /// <summary>
    /// Every `let` of each function of the project that takes no type parameters, in the order the checker settles
    /// them, each after the lets its value holds, with the lambda whose body holds it, for the layout report: a generic
    /// function's locals have a type per instance.
    /// </summary>
    public IReadOnlyList<CheckedLocal> Locals =>
        [.. Hir.Files.SelectMany(file => file.Items).SelectMany(item => item is HirImpl impl ? impl.Methods : item is HirFn fn ? [fn] : [])
            .Where(fn => fn.Body is not null && Read(fn.Generics) is [])
            .SelectMany(fn => Lets(fn.Body!, null).Select(each => new CheckedLocal(fn, each.Lambda, each.Let, StoredOf(each.Let.Binding))))];

    private static IEnumerable<(HirLet Let, HirLambda? Lambda)> Lets(HirNode node, HirLambda? lambda) => node.Children.SelectMany(child =>
        child is HirLet let ? Lets(let, lambda).Append((let, lambda)) : Lets(child, child as HirLambda ?? lambda));

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order.</summary>
    public IReadOnlyList<HirExpression> Arguments(HirCall call) => Calls.Arguments(call);

    /// <summary>
    /// The one dead-arm rule. Whether the subject of <paramref name="match"/> is known, with the first arm whose pattern
    /// <see cref="Holds"/> and that <see cref="Runs"/> in <paramref name="taken"/>. Every other arm is dead: the checker
    /// counts no call site in it, and lowering emits nothing for it, not even a test. A subject of a type parameter is
    /// known only in an instance, where <paramref name="concrete"/> makes each type parameter its concrete type, and its
    /// first arm that runs there is the one it takes. The match is exhaustive, so a known subject always takes an arm.
    /// </summary>
    public bool Picks(HirMatch match, out HirMatchArm? taken, Func<CkType, CkType>? concrete = null)
    {
        taken = null;
        var tested = TypeParameter.Testing(TypeOf(match.Subject)) is not null;

        // Whether a pattern holds is unknown for every pattern or for none: it is the subject that is unknown.
        if (tested ? concrete is null : Holds(match.Arms[0].Pattern, match.Subject, null) is null)
        {
            return false;
        }

        foreach (var arm in match.Arms.Where(arm => tested || Holds(arm.Pattern, match.Subject, null) == true))
        {
            // Outside an instance an arm with a `where` may run or not.
            bool? runs = concrete is not null ? Runs(arm.Body, concrete) : arm.Where is null ? true : null;
            if (runs is not { } lives)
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
    /// The one rule that decides which code runs in an instance: code under the tests <paramref name="under"/> runs
    /// where each holds as it says of the concrete type <paramref name="concrete"/> makes of the type parameter it tests.
    /// A call there is a site of the instance, and code anywhere else is dead in it.
    /// </summary>
    public bool Runs(IReadOnlyList<TypeTest> under, Func<CkType, CkType> concrete) =>
        under.All(test => Admits(test.Test, concrete(test.Parameter)) == test.Holds);

    /// <summary>Whether <paramref name="block"/> <see cref="Runs(IReadOnlyList{TypeTest}, Func{CkType, CkType})"/> under the tests around it.</summary>
    public bool Runs(HirBlock block, Func<CkType, CkType> concrete) => Runs(Read(block.Under), concrete);

    /// <summary>The narrower guard <paramref name="test"/>, a pattern or an arm's `where`, names, or null when it names none.</summary>
    public TypeGuard? Narrower(HirNode test) => test is HirWhere where ? Read(where.Narrower) : test is HirPattern pattern ? Read(pattern.Narrower) : null;

    /// <summary>
    /// The one rule that decides a type test in a specialisation: whether <paramref name="member"/>, the concrete type
    /// the test's subject is there, is a type the narrower guard of <paramref name="test"/>, a pattern or a `where`,
    /// admits. A test without one, `_`, holds of every type.
    /// </summary>
    public bool Admits(HirNode test, CkType member) => Narrower(test) is not { } guard || guard.Admits(member, Roster);

    /// <summary>
    /// The one dead-branch rule. Whether the condition of <paramref name="choice"/> is known, with the branch it takes,
    /// null for none, in <paramref name="taken"/>: an `is` test that <see cref="Decides"/>, or a number
    /// <see cref="Known"/> knows. The other branch is dead, as a dead arm is. An `if`, a written operator's `if` and a
    /// comprehension's filter all choose by it. In an instance a branch that does not <see cref="Runs(HirBlock, Func{CkType, CkType})"/>
    /// is dead too.
    /// </summary>
    public bool Picks(HirIf choice, out HirBlock? taken) => Picks(choice, out taken, out _);

    /// <summary>
    /// <see cref="Picks(HirIf, out HirBlock?)"/>, with the `is` test that decided it in <paramref name="decided"/>, null
    /// when a known number did. A decided test's subject still does its work, as a known match's subject does: lowering
    /// lowers it.
    /// </summary>
    public bool Picks(HirIf choice, out HirBlock? taken, out HirTypeTest? decided)
    {
        decided = choice.Condition as HirTypeTest;
        if (decided is not null && Decides(decided, null) is { } holds)
        {
            taken = holds ? choice.Then : choice.Otherwise;
            return true;
        }

        decided = null;
        return Known.Picks(choice, out taken);
    }

    /// <summary>Whether <paramref name="test"/> holds, as its pattern <see cref="Holds"/> as an arm; null when that is unknown.</summary>
    public bool? Decides(HirTypeTest test, CkType? member) =>
        Holds(test.Pattern, test.Subject, member) is { } holds ? holds != test.Negated : null;

    /// <summary>
    /// Whether <paramref name="pattern"/>, an arm's or an `is` test's, matches <paramref name="subject"/>, or null when
    /// the subject is not known: a variant built where the subject is written or in the `let` without `mut` it reads,
    /// or a number <see cref="Known"/> knows. A guarded type parameter is known only in a specialisation, where it is
    /// <paramref name="member"/>: a pattern holds whose narrower guard admits it. A binding of the whole value and `_`
    /// match every subject.
    /// </summary>
    public bool? Holds(HirPattern pattern, HirExpression subject, CkType? member)
    {
        if (TypeParameter.Testing(TypeOf(subject)) is not null)
        {
            return member is null ? null : Admits(pattern, member);
        }

        var variant = Variant(subject);
        var value = variant is null ? subject.Accept(Known) : null;
        return variant is null && value is null ? null
            : Read(pattern.Variant) is { } named ? named == variant
            : pattern is not HirLiteralPattern literal || Read(literal.Literal.Value) == value;
    }

    /// <summary>
    /// The type tests <paramref name="condition"/> proves where it <paramref name="holds"/>, or where it fails, each
    /// with whether it holds there. A type test proves itself. A written operator's `if`, as `a &amp;&amp; b`, proves
    /// what its condition and its branch's tail prove when only one branch can answer so: `a &amp;&amp; b` holding
    /// proves `a` and `b` hold, and `a || b` failing proves both fail. Anything else proves nothing.
    /// </summary>
    public static IEnumerable<(HirTypeTest Test, bool Holds)> Facts(HirExpression condition, bool holds) =>
        condition is HirTypeTest test ? [(test, holds)]
        : condition is HirIf { Operator: true } written ? Proven(written, holds)
        : [];

    /// <summary>What a written operator's `if` proves where it answers <paramref name="holds"/>; see <see cref="Facts"/>.</summary>
    private static IEnumerable<(HirTypeTest Test, bool Holds)> Proven(HirIf written, bool holds)
    {
        var (then, otherwise) = (written.Then.Tail!, written.Otherwise!.Tail!);
        return (then as HirBool)?.Value == !holds ? [.. Facts(written.Condition, false), .. Facts(otherwise, holds)]
            : (otherwise as HirBool)?.Value == !holds ? [.. Facts(written.Condition, true), .. Facts(then, holds)]
            : [];
    }

    /// <summary>
    /// Whether <paramref name="earlier"/> matches every subject <paramref name="later"/> matches: it is `_` or binds the
    /// whole value, or it names the same case. So where an arm with a `where` before <paramref name="later"/> runs, its
    /// test failed wherever <paramref name="later"/> runs.
    /// </summary>
    public bool Covers(HirPattern earlier, HirPattern later) =>
        (Read(earlier.Variant) is null && earlier is not HirLiteralPattern && Read(earlier.Narrower) is null)
        || (Case(earlier) is { } named && named.Equals(Case(later)));

    /// <summary>The case <paramref name="pattern"/> names, a variant or a type, as the cases of its subject name it; null when it names none.</summary>
    public object? Case(HirPattern pattern) => Read(pattern.Variant) is { } variant ? variant.Name : Member(pattern);

    /// <summary>The one type <paramref name="pattern"/> names of a type parameter, a member of its guard or an instance of the bare `List`; else null.</summary>
    public CkType? Member(HirPattern pattern) => Read(pattern.Narrower) is UnionGuard { Members: [var member] } ? member : null;

    /// <summary>The variant <paramref name="subject"/> is known to be, built there or by the `let` without `mut` it reads.</summary>
    private CheckedRecord? Variant(HirExpression subject) =>
        Built(subject) ?? (Named.Held(Named.Of(subject, Phase)) is { } held ? Variant(held) : null);

    /// <summary>The variant <paramref name="expression"/> builds, a bare name, a path, a record literal or a call; else null.</summary>
    public CheckedRecord? Built(HirExpression expression) => expression is IHirBuilds builds ? Read(builds.Builds) : null;
}
