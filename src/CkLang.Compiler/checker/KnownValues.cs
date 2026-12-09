using System.Globalization;
using System.Numerics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the compiler knows of a value before the program runs, and the one dead-branch rule it decides by.
///
/// Known means three things, and no float value is ever one. An integer: a literal, a decimal literal as its count of
/// units, `true`, `false`, a coercion within the integers, a list's `len()`, an operator, infix or prefix, or a call of
/// a Floor leaf, whose leaf folds over known values, a read of a `let` without `mut` whose value is known, an `if`
/// whose known condition takes a branch of one known expression, and a `::&lt;T&gt;` that calls a type's `widen` on a
/// known value, known through that body as <see cref="Run"/> runs it; an operator written out, as `a &amp;&amp; b`, is
/// the `if` it stands for, and a `let mut` is never known outside a run. A variant: one built where the subject is
/// written, or by the `let` without `mut` it reads. A type: in an instance, the concrete type each type parameter is.
///
/// The rule: an `if` whose condition is known, or a `match` whose subject is known, has exactly one branch or arm that
/// is code, and every other is dead. A type test on a type parameter is known only in an instance, so there it is the
/// same rule, decided per instance. Dead code is type-checked, and a type error in it is still refused. It is not code
/// in any other sense: it lowers to nothing and its locals take no slot, its calls are no call sites, so they add no
/// effect, cycle, stack or instance, and a raise known in it is not refused, since it never runs. The checker, its call
/// graph and the lowering into MIR all read the rule here, and none decides it a second time.
///
/// The checker writes each integer literal's value once, when it reads the literal, and this reads it with
/// <paramref name="phase"/>. <paramref name="runs"/> is false for the known values of dead code.
/// </summary>
public sealed class KnownValues(HirPhase phase, TraitRoster roster, Widening widening, ErrorSink sink, bool runs = true, KnownRun? run = null)
    : IHirExpressionVisitor<Int128?>
{
    private const string OperandSeparator = " and ";

    private KnownValues? _dead;

    /// <summary>
    /// Each known index that runs into a list whose capacity a value parameter gives, by the function whose body holds
    /// it, with that list, the index's value and the type tests around it, which each instance it runs in holds to its
    /// own capacity once the call graph knows the instances.
    /// </summary>
    private readonly Dictionary<HirFn, List<(HirExpression Index, ListType List, Int128 Known, IReadOnlyList<TypeTest> Under)>> _byInstance =
        new(ReferenceEqualityComparer.Instance);

    /// <summary>The known values of dead code: the same values, but a raise there is no refusal and has no value.</summary>
    public KnownValues Dead
    {
        get
        {
            if (!runs)
            {
                return this;
            }

            _dead ??= new(phase, roster, widening, sink, runs: false, run);
            return _dead;
        }
    }

    /// <summary>
    /// <paramref name="value"/>, which the compiler knows at compile time, when <paramref name="type"/> holds it. One
    /// that does not fit is refused at <paramref name="at"/>, never truncated and never left to wrap.
    /// </summary>
    public static Int128 Fit(Int128 value, CkType type, HirSpan at, ErrorSink sink) => type.Accept(new Fitting(value, at, sink));

    /// <summary><paramref name="value"/>, exact however large, when <paramref name="integer"/> holds it; else refused at <paramref name="at"/>.</summary>
    public static Int128 FitExact(BigInteger value, IntegerType integer, HirSpan at, ErrorSink sink)
    {
        if (value < integer.Min || value > integer.Max)
        {
            throw DoesNotFit(value, integer, at, sink);
        }

        return (Int128)value;
    }

    /// <summary>
    /// When the value of <paramref name="expression"/> is known, <paramref name="target"/> must hold it, else it is
    /// refused at <paramref name="at"/>: a value that does not fit raises whenever it runs. In dead code it never runs.
    /// </summary>
    public void Held(HirExpression expression, IntegerType target, HirSpan at)
    {
        if (runs && expression.Accept(this) is { } value)
        {
            Fit(value, target, at, sink);
        }
    }

    /// <summary>
    /// When <paramref name="index"/> is known, it must lie inside the capacity of <paramref name="list"/>, else it is
    /// refused: the read raises whenever it runs. In dead code it never runs. A capacity from a value parameter is
    /// known in each instance, so <see cref="RequireInstances"/> holds the index to the capacity of each instance of
    /// <paramref name="function"/>, whose body holds it, where the type tests <paramref name="under"/> it let it run.
    /// Only a function takes a value parameter, so an index outside every function has a capacity known where it is.
    /// </summary>
    public void Inside(HirExpression index, ListType list, IReadOnlyList<TypeTest> under, HirFn? function)
    {
        if (!runs || index.Accept(this) is not { } known)
        {
            return;
        }

        if (known >= 0 && list.Known is null)
        {
            // Only a function takes a value parameter, so a capacity known in its instances alone lies in one.
            var owner = function ?? throw new InvalidOperationException(
                $"compiler bug: the index `{Spans.Text(index.Span)}` into {list} lies outside every function, though only a function takes a value parameter");
            if (!_byInstance.TryGetValue(owner, out var indexes))
            {
                indexes = [];
                _byInstance[owner] = indexes;
            }

            indexes.Add((index, list, known, under));
            return;
        }

        if (known < 0 || known >= list.Known)
        {
            throw Outside(index, known, list, "");
        }
    }

    /// <summary>
    /// Refuses the first known index in the body of <paramref name="function"/> that lies past the capacity of its list
    /// in an instance <paramref name="program"/>'s call graph pins it to and in which it runs, naming that instance. In
    /// an instance whose type tests leave it dead it never runs, as a dead branch's call is no call site there.
    /// </summary>
    public void RequireInstances(HirFn function, CheckedProgram program)
    {
        if (!_byInstance.TryGetValue(function, out var indexes))
        {
            return;
        }

        var generics = program.Read(function.Generics) ?? [];
        foreach (var pinned in program.Calls.Instances(function, program))
        {
            foreach (var (index, list, known, _) in indexes.Where(each => Runs(each.Under, type => Substitution.Of(type, function, pinned))))
            {
                var instance = (ListType)Substitution.Of(list, function, pinned);
                if (known >= instance.Known)
                {
                    var at = string.Join(", ", generics.Zip(pinned, (parameter, type) => $"{parameter.Name} = {type}"));
                    throw Outside(index, known, instance, $" in the instance of `{function.Name.Text}` at {at}");
                }
            }
        }
    }

    private ReportedRefusal Outside(HirExpression index, Int128 known, ListType list, string instance)
    {
        var last = list.Known is { } capacity ? $"{capacity - 1}" : $"{list.Capacity} - 1";
        var help = $"An index of {list} lies from 0 to {last}.";
        return Refuse.At(sink, index, $"index {known} is outside the declared size bound {list.Capacity}{instance}", help, ErrorCodes.IndexOutsideBound);
    }

    /// <summary>
    /// A `let` without `mut` holds its value at every read, so the value of each read is the let's; a constant's, its
    /// value. In a run of a body, a parameter, a value parameter and a `let` hold what the run holds.
    /// </summary>
    public Int128? VisitName(HirName name)
    {
        var symbol = Named.Of(name, phase);
        if (run is not null && run.Owns(symbol))
        {
            return run.Read(symbol);
        }

        return Named.Held(name, phase)?.Accept(this);
    }

    public Int128? VisitInteger(HirInteger literal) => literal.Value.Read(phase);

    /// <summary>A decimal is known as its count of units; a float is no integer, so no value of it is known.</summary>
    public Int128? VisitFraction(HirFraction literal) => literal.Units.Read(phase);

    public Int128? VisitString(HirString literal) => null;

    public Int128? VisitChar(HirChar literal) => literal.Value;

    public Int128? VisitList(HirList list) => null;

    public Int128? VisitApply(HirApply application) => Fold(application.Resolved.Read(phase), application);

    /// <summary>
    /// The value of <paramref name="application"/> when its leaf's arguments are known. A leaf whose fold answers
    /// nothing raises on them, on a zero divisor or a shift amount outside the width, so the raise is refused at the
    /// application. An exact answer past the type the leaf works at raises too, and is refused by its exact value, the
    /// type named as its first operand's type is written, as `Int` for `i64`. In dead code neither is refused, and the
    /// raise has no value; nor is a failure a named arithmetic function answers as a value, as `T::checked(e)` answers
    /// every one and `T::wrap(e)` an overflow: the proofs, which know its operands too, send its path straight to its
    /// answer.
    /// </summary>
    private Int128? Fold(ResolvedOperator? operation, HirExpression application)
    {
        if (operation is not { Leaf: { } leaf, Integer: { } type, Arguments: var arguments } resolved)
        {
            return null;
        }

        if (arguments.Count != leaf.Arity || !FloorOperations.Folds(leaf.Operation))
        {
            return null;
        }

        var values = new List<Int128>();
        foreach (var argument in arguments)
        {
            if (argument.Accept(this) is not { } value)
            {
                return null;
            }

            values.Add(value);
        }

        var answer = FloorOperations.Fold(leaf.Operation, type.Format, values);
        if (answer is null)
        {
            var raises = FloorOperations.Divides(leaf.Operation) ? RaiseKind.DivideByZero : RaiseKind.ShiftPastWidth;
            if (!Refuses(resolved, raises))
            {
                return null;
            }

            var operands = string.Join(OperandSeparator, values.Select(value => value.ToString(CultureInfo.InvariantCulture)));
            if (run is not null)
            {
                throw run.Raised(sink, $"`{Spans.Text(application.Span)}` raises: `{leaf}` refuses the operands {operands}", ErrorCodes.KnownRaise);
            }

            throw Refuse.At(sink, application.Span,
                $"`{Spans.Text(application.Span)}` raises whenever it runs: `{leaf}` refuses the operands {operands}, which are known at compile time",
                "Write a divisor other than zero, or a shift amount from 0 to below the width.", ErrorCodes.KnownRaise);
        }

        if (answer >= type.Min && answer <= type.Max)
        {
            return (Int128)answer;
        }

        if (!Refuses(resolved, RaiseKind.IntegerOverflow))
        {
            return null;
        }

        var named = type;
        if (arguments[0].Type.Holds(phase) && arguments[0].Type.Read(phase) is IntegerType written && written.Equals(type))
        {
            named = written;
        }

        if (run is not null)
        {
            throw run.Raised(sink,
                $"`{Spans.Text(application.Span)}` answers {answer.Value.ToString(CultureInfo.InvariantCulture)}, which does not fit `{named}`, which holds {named.Min} to {named.Max}",
                ErrorCodes.KnownValueDoesNotFit);
        }

        throw DoesNotFit(answer.Value, named, application.Span, sink);
    }

    /// <summary>
    /// Whether a raise of <paramref name="kind"/> that <paramref name="resolved"/> is known to take is refused: where it
    /// runs, and no named arithmetic function answers it.
    /// </summary>
    private bool Refuses(ResolvedOperator resolved, RaiseKind kind)
    {
        if (!runs)
        {
            return false;
        }

        return resolved.Spelling is not { } spelling || !spelling.Answers(kind);
    }

    /// <summary>
    /// The refusal of <paramref name="value"/>, known at compile time and named exactly, at <paramref name="at"/>, where
    /// <paramref name="integer"/> does not hold it.
    /// </summary>
    private static ReportedRefusal DoesNotFit(BigInteger value, IntegerType integer, HirSpan at, ErrorSink sink) =>
        Refuse.At(sink, at,
            $"the value {value.ToString(CultureInfo.InvariantCulture)} does not fit `{integer}`, which holds {integer.Min} to {integer.Max}; a value known at compile time is refused, never truncated",
            "Write a value the target type holds.", ErrorCodes.KnownValueDoesNotFit);

    /// <summary>An `is` test's value is known only to <see cref="Decides"/>, since its subject still does its work.</summary>
    public Int128? VisitTypeTest(HirTypeTest test) => null;

    /// <summary>The value of <paramref name="coercion"/>, as <see cref="Converted"/> says.</summary>
    public Int128? VisitCoercion(HirCoercion coercion)
    {
        var into = coercion.Type.Read(phase);
        var from = coercion.Value.Type.Read(phase);
        if (from is null || into is null)
        {
            return null;
        }

        return Converted(coercion, from, into);
    }

    /// <summary>
    /// The value of <paramref name="coercion"/>, which converts a value of <paramref name="from"/> into
    /// <paramref name="into"/>. A coercion keeps the integer it converts, but for one that calls a type's `widen`, alone
    /// or as a newtype's representation, whose value is what that `widen` answers on it, known through its body as
    /// <see cref="Run"/> says, which runs on the value known or not, since what the body computes of its value
    /// parameters alone is known; a coercion into a float makes no integer, so its value is not known.
    /// </summary>
    public Int128? Converted(HirCoercion coercion, CkType from, CkType into)
    {
        if (into is FloatType)
        {
            return null;
        }

        var value = coercion.Value.Accept(this);
        if (widening.Encoded(from, into) is not { } widener)
        {
            return value;
        }

        return Run(widener.Method, widener.Types, [value], coercion);
    }

    /// <summary>
    /// The value a call of <paramref name="function"/> at <paramref name="types"/>, the instance it calls, answers on
    /// <paramref name="arguments"/>, each null where it is not known when compiling, for the call at <paramref name="at"/>:
    /// the call is known through its body, which runs now on them, step by step as it would when the program runs, and
    /// what it computes of an unknown value is not known. A branch on a value not known, a statement it cannot run yet,
    /// a body the checker has not read, a run past
    /// <see cref="KnownRun.MostSteps"/> steps or <see cref="KnownRun.MostDepth"/> runs deep leaves the answer to the
    /// running program. A run that raises, as a leaf whose answer its type does not hold, raises whenever the call does,
    /// and is refused at the program's call; in dead code it never runs, and it has no value.
    /// </summary>
    public Int128? Run(HirFn function, IReadOnlyList<CkType> types, IReadOnlyList<Int128?> arguments, HirExpression at)
    {
        if (function.Body is not { Tail: { } tail } body || !Read(tail.Type))
        {
            return null;
        }

        if (run is { Depth: >= KnownRun.MostDepth })
        {
            return null;
        }

        if (KnownRun.Of(function, types, arguments, at, run) is not { } running)
        {
            return null;
        }

        var values = new KnownValues(phase, roster, widening, sink, runs, running);
        var steps = new KnownSteps(values, running, phase);
        if (!steps.Ran(body.Statements))
        {
            return null;
        }

        return tail.Accept(values);
    }

    public Int128? VisitPath(HirPath path) => Named.Held(path, phase)?.Accept(this);

    /// <summary>
    /// A call of a Floor leaf folds as an operator does. `xs.len()` is the slots of xs, known whenever its type is a
    /// list whose capacity is known and reading xs does no work: a name, or a field of one. Any other call is not
    /// known. The checker writes what a call of a list's method calls as it types the call, so while it runs a call it
    /// has not written that of calls none.
    /// </summary>
    public Int128? VisitCall(HirCall call)
    {
        if (Read(call.Floor) && call.Floor.Read(phase) is { } floor)
        {
            return Fold(floor, call);
        }

        if (!phase.Sealed && !call.OfList.Holds(phase))
        {
            return null;
        }

        if (call.OfList.Read(phase) is not { Method: ListMethod.Len, List: var list } || !Quiet(list))
        {
            return null;
        }

        if (list.Type.Read(phase) is ListType { Known: { } slots })
        {
            return slots;
        }

        return null;
    }

    /// <summary>Whether the checker wrote <paramref name="slot"/>: it has, once it is done, or while it runs, where it holds it.</summary>
    private bool Read<T>(Slot<T> slot) => phase.Sealed || slot.Holds(phase);

    /// <summary>Whether reading <paramref name="place"/> does no work: a name, or a field of a place that does none.</summary>
    private static bool Quiet(HirExpression place)
    {
        if (place is HirName)
        {
            return true;
        }

        return place is HirField field && Quiet(field.Target);
    }

    /// <summary>
    /// A known number makes one branch code, whose value is known when that branch is one known expression. A known
    /// `is` test does not make the value known: its subject still does its work.
    /// </summary>
    public Int128? VisitIf(HirIf conditional) =>
        Choose(conditional) is { Work: null, Code: { Statements.Count: 0, Tail: { } value } } ? value.Accept(this) : null;

    /// <summary>The value of a match is not known yet, though <see cref="Arms"/> knows the arms that are code.</summary>
    public Int128? VisitMatch(HirMatch match) => null;

    public Int128? VisitRecord(HirRecord record) => null;

    public Int128? VisitField(HirField field) => Named.ConstantPart(field)?.Accept(this);

    /// <summary>A mock's state changes as its functions run, so the compiler knows no value a read of it answers.</summary>
    public Int128? VisitMockRead(HirMockRead read) => null;

    public Int128? VisitIndex(HirIndex index) => null;

    public Int128? VisitCollect(HirCollect collect) => null;

    public Int128? VisitAwait(HirAwait awaited) => null;

    public Int128? VisitBool(HirBool literal) => ConcreteBool.Truth(literal.Value);

    /// <summary>The value the literal of <paramref name="pattern"/> matches: its integer, or the integer its truth is.</summary>
    public Int128 Matched(HirLiteralPattern pattern) =>
        pattern.Literal.Accept(this) ?? throw new InvalidOperationException($"the pattern `{Spans.Text(pattern.Span)}` lies in a tree the checker did not read");

    public Int128? VisitLambda(HirLambda lambda) => null;

    /// <summary>
    /// The rule at an `if`: the branch of <paramref name="choice"/> that is code, null for the `else` it lacks, when
    /// the rule decides one, and the part of its condition that still runs. A known `is` test decides it, and its
    /// subject still does its work; a known number decides it and does none. In an instance, where
    /// <paramref name="concrete"/> makes each type parameter its concrete type, a branch whose type tests fail there is
    /// dead too, and the condition does its work. Null when the running program decides, and both branches are code.
    /// </summary>
    public Choice? Choose(HirIf choice, Func<CkType, CkType>? concrete = null)
    {
        if (choice.Condition is HirTypeTest test && Decides(test, null) is { } holds)
        {
            var decided = holds ? choice.Then : choice.Otherwise;
            return new(decided, test.Subject);
        }

        if (choice.Condition.Accept(this) is { } value)
        {
            var decided = value != 0 ? choice.Then : choice.Otherwise;
            return new(decided, null);
        }

        if (concrete is null)
        {
            return null;
        }

        var then = Runs(choice.Then, concrete);
        if (!then)
        {
            return new(choice.Otherwise, choice.Condition);
        }

        if (choice.Otherwise is { } otherwise && !Runs(otherwise, concrete))
        {
            return new(choice.Then, choice.Condition);
        }

        return null;
    }

    /// <summary>The branch of an `if` that is code, null for a missing `else`, and the part of its condition that still runs.</summary>
    public sealed record Choice(HirBlock? Code, HirExpression? Work);

    /// <summary>
    /// The rule at a `match`: the arms of <paramref name="match"/> that are code. What is known of the subject leaves
    /// dead every arm whose pattern fails it, at any depth, and every arm after the first that holds it without a
    /// `where`, so only the arms that may take it stay code; the match is exhaustive, so one always does. A subject
    /// known whole holds or fails every pattern, and keeps one arm of code. A `where` is decided only in an instance,
    /// where <paramref name="concrete"/> makes each type parameter its concrete type: there every arm whose type tests
    /// fail is dead, and a subject known whole takes the first arm that is left. A subject of a type parameter is known
    /// only there.
    /// </summary>
    public IReadOnlyList<HirMatchArm> Arms(HirMatch match, Func<CkType, CkType>? concrete = null)
    {
        var tested = TypeParameter.Testing(match.Subject.Type.Read(phase)!) is not null;
        IReadOnlyList<HirMatchArm> may = match.Arms;
        var known = concrete is not null;
        if (!tested)
        {
            var holds = match.Arms.ToDictionary(arm => arm, arm => Holds(arm.Pattern, match.Subject, null));
            may = Holding(match, holds);
            known = may.All(arm => holds[arm] is not null);
        }

        if (concrete is null)
        {
            return may;
        }

        var code = may.Where(arm => Runs(arm.Body, concrete)).ToList();
        if (!known)
        {
            return code;
        }

        if (code.Count == 0)
        {
            throw new InvalidOperationException("a known subject matched no arm, though the arms without a `where` cover it");
        }

        return [code[0]];
    }

    /// <summary>
    /// The arms of <paramref name="match"/> whose pattern may hold its subject, as <paramref name="holds"/> says, up to
    /// the first that holds it without a `where`, which takes it whatever the tests of the arms before it say.
    /// </summary>
    private static IReadOnlyList<HirMatchArm> Holding(HirMatch match, IReadOnlyDictionary<HirMatchArm, bool?> holds)
    {
        var holding = match.Arms.Where(arm => holds[arm] != false).ToList();
        var first = holding.FindIndex(arm => holds[arm] == true && arm.Where is null);
        return first < 0 ? holding : holding[..(first + 1)];
    }

    /// <summary>
    /// The rule in an instance: code under the type tests <paramref name="under"/> is code where each holds as it says
    /// of the concrete type <paramref name="concrete"/> makes of the type parameter it tests, and dead anywhere else.
    /// </summary>
    public bool Runs(IReadOnlyList<TypeTest> under, Func<CkType, CkType> concrete) =>
        under.All(test => Admits(test.Test, concrete(test.Parameter)) == test.Holds);

    /// <summary>Whether <paramref name="block"/> <see cref="Runs(IReadOnlyList{TypeTest}, Func{CkType, CkType})"/> under the type tests around it.</summary>
    public bool Runs(HirBlock block, Func<CkType, CkType> concrete) => Runs(block.Under.Read(phase), concrete);

    /// <summary>Whether <paramref name="test"/> holds, as its pattern <see cref="Holds"/> as an arm; null when that is unknown.</summary>
    public bool? Decides(HirTypeTest test, CkType? member) =>
        Holds(test.Pattern, test.Subject, member) is { } holds ? holds != test.Negated : null;

    /// <summary>
    /// Whether <paramref name="pattern"/>, an arm's or an `is` test's, matches <paramref name="subject"/>, or null when
    /// what it tests of the subject is not known. A type parameter is known only in an instance, where it is
    /// <paramref name="member"/>: a pattern holds whose narrower guard admits it.
    /// </summary>
    private bool? Holds(HirPattern pattern, HirExpression subject, CkType? member)
    {
        if (TypeParameter.Testing(subject.Type.Read(phase)!) is null)
        {
            return Holds(pattern, subject);
        }

        if (member is null)
        {
            return null;
        }

        return Admits(pattern, member);
    }

    /// <summary>
    /// Whether <paramref name="pattern"/> matches the value of <paramref name="subject"/>, or null when what it tests is
    /// not known, as of a part whose value only the running program knows, <paramref name="subject"/> null: a side, a
    /// variant and a literal hold of the value they name, and then each pattern they hold of its part, left to right. A
    /// binding and `_` match every value.
    /// </summary>
    private bool? Holds(HirPattern pattern, HirExpression? subject)
    {
        if (pattern.Side.Read(phase) is { } side)
        {
            return HoldsSide(pattern, subject, side);
        }

        if (pattern.Variant.Read(phase) is { } named)
        {
            return HoldsVariant(pattern, subject, named);
        }

        if (pattern is HirLiteralPattern literal)
        {
            return subject?.Accept(this) is { } value ? Matched(literal) == value : null;
        }

        return Parts(pattern, Building(subject));
    }

    /// <summary>Whether the side <paramref name="side"/> of a union that <paramref name="pattern"/> names is the one <paramref name="subject"/> holds, and each pattern it holds matches its part.</summary>
    private bool? HoldsSide(HirPattern pattern, HirExpression? subject, CkType side)
    {
        var value = subject is null ? null : SideValue(subject);
        if (value is null)
        {
            return null;
        }

        if (value.Type.Read(phase) != side)
        {
            return false;
        }

        return Parts(pattern, Builder(value));
    }

    /// <summary>
    /// Whether the variant <paramref name="named"/> that <paramref name="pattern"/> names is the one <paramref name="subject"/>
    /// builds, and each pattern it holds matches its part. A coercion into another instance of its data type keeps its
    /// variant, so the variant is known by its declaration.
    /// </summary>
    private bool? HoldsVariant(HirPattern pattern, HirExpression? subject, CheckedRecord named)
    {
        var builder = Building(subject);
        var variant = builder is null ? null : Built(builder);
        if (variant is null)
        {
            return null;
        }

        if (variant.Declaration != named.Declaration)
        {
            return false;
        }

        return Parts(pattern, builder);
    }

    /// <summary>The literal that builds the value of <paramref name="subject"/>, null where it is not known or <paramref name="subject"/> is null.</summary>
    private HirExpression? Building(HirExpression? subject) => subject is null ? null : Builder(subject);

    /// <summary>
    /// Whether each pattern <paramref name="pattern"/> holds matches the part <paramref name="built"/>, the literal
    /// that builds the value, writes for it: false when one fails, null when one is not known, else true.
    /// </summary>
    private bool? Parts(HirPattern pattern, HirExpression? built)
    {
        IReadOnlyList<HirPatternField> fields = (pattern as HirVariantPattern)?.Values?.Fields ?? [];
        var known = true;
        foreach (var field in fields)
        {
            var holds = Holds(field.Pattern, Part(built, field));
            if (holds == false)
            {
                return false;
            }

            if (holds is null)
            {
                known = false;
            }
        }

        if (!known)
        {
            return null;
        }

        return true;
    }

    /// <summary>The value the literal <paramref name="built"/> writes for the part <paramref name="field"/> matches, or null where it is not written there.</summary>
    private static HirExpression? Part(HirExpression? built, HirPatternField field)
    {
        if (built is HirCall { Arguments: [var only] } && field.Name is null)
        {
            return only;
        }

        if (built is HirRecord record)
        {
            return record.Fields.FirstOrDefault(each => each.Name.Text == field.Name?.Text)?.Value;
        }

        return null;
    }

    /// <summary>
    /// Whether <paramref name="member"/>, the concrete type the subject of <paramref name="test"/> is in an instance,
    /// is a type the narrower guard of the test, a pattern or a `where`, admits. A test without one, `_`, holds of
    /// every type.
    /// </summary>
    private bool Admits(HirNode test, CkType member)
    {
        if (Narrower(test) is not { } guard)
        {
            return true;
        }

        return guard.Admits(member, roster);
    }

    /// <summary>The narrower guard <paramref name="test"/>, a pattern or an arm's `where`, names, or null when it names none.</summary>
    public TypeGuard? Narrower(HirNode test)
    {
        if (test is HirWhere where)
        {
            return where.Narrower.Read(phase);
        }

        if (test is HirPattern pattern)
        {
            return pattern.Narrower.Read(phase);
        }

        return null;
    }

    /// <summary>
    /// The value of a side the union value <paramref name="subject"/> is known to hold: a value of a side written where a
    /// union is expected, there, in the `let` without `mut` it reads, or in the value a coercion into a union converts;
    /// null where only the running program knows, as for a call's.
    /// </summary>
    private HirExpression? SideValue(HirExpression subject)
    {
        if (subject.Type.Read(phase) is not UnionType)
        {
            return subject;
        }

        if (subject is HirCoercion coercion)
        {
            return Kept(SideValue(coercion.Value), (UnionType)subject.Type.Read(phase)!);
        }

        if (Named.Held(subject, phase) is { } held)
        {
            return SideValue(held);
        }

        return null;
    }

    /// <summary>
    /// <paramref name="side"/>, the value a coercion into <paramref name="union"/> converts, where the union has its type
    /// as a side. A side that widens is a value of another type there, a `String&lt;3&gt;` a `String&lt;8&gt;`, which only the
    /// running program holds, so it is null.
    /// </summary>
    private HirExpression? Kept(HirExpression? side, UnionType union) =>
        side is not null && union.Sides.Contains(side.Type.Read(phase)!) ? side : null;

    /// <summary>
    /// The literal that builds the value of <paramref name="subject"/>: a variant or a record built there, by the `let`
    /// without `mut` it reads, or by the value it coerces, which a data value coerces into its own type or another
    /// instance of it; else null.
    /// </summary>
    private HirExpression? Builder(HirExpression subject)
    {
        if (subject is HirCoercion coercion)
        {
            return Builder(coercion.Value);
        }

        if (Built(subject) is not null || subject is HirRecord)
        {
            return subject;
        }

        if (Named.Held(subject, phase) is { } held)
        {
            return Builder(held);
        }

        return null;
    }

    /// <summary>The variant <paramref name="expression"/> builds, a bare name, a path, a record literal or a call; else null.</summary>
    public CheckedRecord? Built(HirExpression expression) => expression is IHirBuilds builds ? builds.Builds.Read(phase) : null;

    /// <summary>A known value fits an integer type that holds it; a value of any other type is taken as it is.</summary>
    private sealed class Fitting(Int128 value, HirSpan at, ErrorSink sink) : ICkTypeVisitor<Int128>
    {
        public Int128 VisitInteger(IntegerType integer)
        {
            if (!integer.Holds(value))
            {
                throw DoesNotFit(value, integer, at, sink);
            }

            return value;
        }

        public Int128 VisitBool(BoolType truth) => value;

        public Int128 VisitChar(CharType character) => value;

        public Int128 VisitFloat(FloatType number) => value;

        public Int128 VisitList(ListType list) => value;

        public Int128 VisitRecord(RecordType record) => value;

        public Int128 VisitData(DataType data) => value;

        /// <summary>A distinct type holds the values its representation holds.</summary>
        public Int128 VisitDistinct(DistinctType distinct) => distinct.Representation.Accept(this);

        public Int128 VisitUnion(UnionType union) => value;

        public Int128 VisitUnit(UnitType unit) => value;

        public Int128 VisitFn(FnType fn) => value;

        public Int128 VisitParameter(TypeParameter parameter) => value;

        public Int128 VisitValue(ValueArgument argument) => value;

        public Int128 VisitSize(ComputedSize size) => value;

        public Int128 VisitSet(FieldSetType set) => value;

        public Int128 VisitError(ErrorType error) => value;
    }
}
