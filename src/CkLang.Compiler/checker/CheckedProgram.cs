using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on beside the slots it writes into the HIR: every record and data type, the roster of impls,
/// the call graph, and the stdlib's `Int` and `Bool`, with the phase whose slots every later phase reads. It holds the
/// one place code is decided before run time: a type test on a type parameter, which each instance decides, since a
/// trait or a union is never a run-time type. Every other `if` and `match` runs every branch and arm the program wrote.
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
    /// The arm of <paramref name="match"/> that runs in an instance, where <paramref name="concrete"/> makes each type
    /// parameter its concrete type, when its subject is of a type parameter: the first arm that
    /// <see cref="Runs(HirBlock, Func{CkType, CkType})"/> there. A trait or a union is never a run-time type, so each
    /// instance decides such a match, and every other arm is no code of that instance. Null for any other subject, whose
    /// match tests every arm the program wrote at run time.
    /// </summary>
    public HirMatchArm? Taken(HirMatch match, Func<CkType, CkType> concrete) =>
        TypeParameter.Testing(TypeOf(match.Subject)) is null ? null
        : match.Arms.FirstOrDefault(arm => Runs(arm.Body, concrete))
            ?? throw new InvalidOperationException("an instance runs no arm of a match on a type parameter, though the arms without a `where` cover it");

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
    /// Whether the `is` test <paramref name="test"/> of a type parameter holds in an instance, where the subject is the
    /// concrete type <paramref name="member"/>: its pattern's narrower guard <see cref="Admits"/> it. Null for a test of
    /// any other subject, which the running program decides.
    /// </summary>
    public bool? Decides(HirTypeTest test, CkType member) =>
        TypeParameter.Testing(TypeOf(test.Subject)) is null ? null : Admits(test.Pattern, member) != test.Negated;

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

    /// <summary>The variant <paramref name="expression"/> builds, a bare name, a path, a record literal or a call; else null.</summary>
    public CheckedRecord? Built(HirExpression expression) => expression is IHirBuilds builds ? Read(builds.Builds) : null;
}
