using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the checker hands on beside the slots it writes into the HIR: every record and data type, the roster of impls,
/// the call graph, what the compiler knows before the program runs, and the stdlib's language items, with the phase
/// whose slots every later phase reads.
/// </summary>
public sealed class CheckedProgram(HirProgram hir, HirPhase phase, RecordSet records, TraitRoster roster, Widening widening, HirTrait? literal, LanguageItems items, ErrorSink sink)
{
    public HirProgram Hir { get; } = hir;

    /// <summary>The checker's phase, whose slots it reads, and every later phase once it is sealed.</summary>
    public HirPhase Phase { get; } = phase;

    public RecordSet Records { get; } = records;

    public TraitRoster Roster { get; } = roster;

    /// <summary>The one rule by which a value converts into another type and loses nothing.</summary>
    public Widening Widening { get; } = widening;

    /// <summary>The stdlib's `Literal`, by which a newtype names the door a literal goes through, or null when it declares none.</summary>
    public HirTrait? Literal { get; } = literal;

    public CallGraph Calls { get; } = new(phase, sink);

    public KnownValues Known { get; } = new(phase, roster, widening, sink);

    /// <summary>The stdlib's `Int`, `Bool`, `Char` and `Unit`.</summary>
    public LanguageItems Items { get; } = items;

    /// <summary>What the checker wrote into <paramref name="slot"/>.</summary>
    public T Read<T>(Slot<T> slot) => slot.Read(Phase);

    /// <summary>The type of <paramref name="expression"/>, whose value is used.</summary>
    public CkType TypeOf(HirExpression expression) =>
        Read(expression.Type) ?? throw new InvalidOperationException($"`{Spans.Text(expression)}` answers no value, so it has no type");

    /// <summary>
    /// The type of the value the local <paramref name="local"/> declares holds: a parameter's, a `let`'s binding's, a
    /// loop variable's, or a pattern's or one of its values'; or of a field of a mock's state, which the mock's functions
    /// read and write as a local. A local in a tree the checker refused holds
    /// <see cref="ErrorType"/>.
    /// </summary>
    public CkType StoredOf(HirNode local)
    {
        if (local is HirLocalParameter parameter)
        {
            return Read(parameter.Stored);
        }

        if (local is HirBinding binding)
        {
            return Read(binding.Stored);
        }

        if (local is HirLoopVariable variable)
        {
            return Read(variable.Stored);
        }

        if (local is IHirLocalPattern pattern)
        {
            return Read(pattern.Stored);
        }

        if (local is HirStateField field)
        {
            return Read(field.Stored);
        }

        throw new InvalidOperationException($"`{local}` declares no local, so it stores no type");
    }

    /// <summary>
    /// Every `let` of each function of the project that takes no type parameters, in the order the checker settles
    /// them, each after the lets its value holds, with the lambda whose body holds it, for the layout report: a generic
    /// function's locals have a type per instance.
    /// </summary>
    public IReadOnlyList<CheckedLocal> Locals =>
        [.. Hir.Sources.SelectMany(file => file.Items).SelectMany(item => item is HirImpl impl ? impl.Methods : item is HirFn fn ? [fn] : [])
            .Where(fn => fn.Body is not null && Read(fn.Generics) is [])
            .SelectMany(fn => Lets(fn.Body!, null).Select(each => new CheckedLocal(fn, each.Lambda, each.Let, StoredOf(each.Let.Binding))))];

    /// <summary>
    /// Each `let` under <paramref name="node"/>, with the lambda whose instance holds it: <paramref name="lambda"/>, or one
    /// inside node. A step of a pipe is code of the function around it, so its lets are that function's.
    /// </summary>
    private static IEnumerable<(HirLet Let, HirLambda? Lambda)> Lets(HirNode node, HirLambda? lambda) => node.Children.SelectMany(child =>
        child is HirLet let ? Lets(let, lambda).Append((let, lambda)) : Lets(child, child is HirLambda { Step: false } inner ? inner : lambda));

    /// <summary>The value of each parameter of the callee of <paramref name="call"/>, in order.</summary>
    public IReadOnlyList<HirExpression> Arguments(HirCall call) => Calls.Arguments(call);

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
    /// The case <paramref name="pattern"/> names, a variant, a type of a type parameter or a side of a union, as the cases
    /// of its subject name it; null when it names none.
    /// </summary>
    public object? Case(HirPattern pattern) => Read(pattern.Variant) is { } variant ? variant.Name : Member(pattern) ?? Read(pattern.Side);

    /// <summary>
    /// The one type <paramref name="pattern"/> names of a type parameter, a member of its guard; else null.
    /// </summary>
    public CkType? Member(HirPattern pattern) => Read(pattern.Narrower) is UnionGuard { Members: [var member] } ? member : null;
}
