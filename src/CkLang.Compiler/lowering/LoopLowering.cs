using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers every loop to one shape: a head that tests whether the loop goes on, and the body. A `while&lt;N&gt;` also
/// has a guard that counts the iterations and raises before iteration N+1 begins. A `for` needs none: over a list it
/// goes on while its counter lies below the live length, which never passes the capacity, and over a known N while
/// the counter lies below N. Each iteration first copies its element, and the counter as its index, into the loop's variables, which take
/// slots named in the instance <paramref name="scope"/> stands in and join <paramref name="locals"/>. A comprehension
/// is such a loop that appends the element of each iteration its filter keeps to its destination. Expressions lower
/// through <paramref name="lower"/>, statements through <paramref name="statements"/>, and a body whose value is
/// unused and a filter through <paramref name="branches"/>; its owner hands them in.
/// </summary>
public sealed class LoopLowering(IrBuilder builder, Words words, Layouts layouts, LiteralWriter literals, ListAppends appends,
    CheckedProgram program, CallScope scope, Dictionary<Node, LoweredValue> locals, Func<Expression, LoweredValue> lower,
    Action<IEnumerable<Statement>> statements, BranchLowering branches)
{
    private const string Head = "while_head";
    private const string Guard = "while_guard";
    private const string Exceeded = "while_exceeded";
    private const string Body = "while_body";
    private const string Exit = "while_exit";

    public void While(WhileStatement loop) =>
        Loop(_ => words.AsWord(lower(loop.Condition)), program.Bounds.Of(loop), _ => { }, () => branches.Valueless(loop.Body));

    public void For(ForStatement loop) => Over(loop.Clause, () => branches.Valueless(loop.Body));

    /// <summary>
    /// Writes <paramref name="comprehension"/> into <paramref name="target"/>, a list of <paramref name="type"/>: its
    /// length is zero, and each kept iteration appends its element. The capacity holds every iteration, as the checker
    /// made sure.
    /// </summary>
    public void Comprehend(IrPlace target, ListType type, ComprehensionExpression comprehension)
    {
        var length = ListLength.Of(target, (BoundedLayout)layouts.Of(type));
        builder.Emit(new IrStoreConst(length.Place, 0, length.Kind));
        Over(comprehension.Clause, () =>
        {
            if (comprehension.Filter is { } filter)
            {
                branches.Branch(filter, comprehension.Body, null, body => Write(target, type, body));
            }
            else
            {
                Write(target, type, comprehension.Body);
            }
        });
    }

    /// <summary>A comprehension's body: its statements, then its value appended to <paramref name="target"/>.</summary>
    private void Write(IrPlace target, ListType type, Block body)
    {
        statements(body.Statements);
        appends.Append(target, type, at => literals.WriteInto(at, type.Element, body.Tail!));
    }

    /// <summary>The loop of a `for` clause: its variables, how it goes on, and the element of each iteration.</summary>
    private void Over(ForClause clause, Action body)
    {
        var (goesOn, element) = program.Types.Of(clause.Iterable) is ListType list
            ? OverList(clause.Iterable, list)
            : OverRange(program.Bounds.Of(clause));
        var value = Declare(clause.Value);
        var index = clause.Index is { } variable ? Declare(variable) : null;
        Loop(goesOn, null, counter =>
        {
            words.Store(value.Place, value.Stored, element(counter));
            if (index is not null)
            {
                words.Store(index.Place, index.Stored, builder.Word(counter));
            }
        }, body);
    }

    /// <summary>Over a known <paramref name="count"/>: the loop goes on below it, and the element is the counter.</summary>
    private (Func<IrSlot, IrSlot> GoesOn, Func<IrSlot, LoweredValue> Element) OverRange(Int128 count) =>
        (counter => Below(counter, () => builder.Constant(count)), builder.Word);

    /// <summary>Over a list: the loop goes on below the live length, and the element lies at the counter.</summary>
    private (Func<IrSlot, IrSlot> GoesOn, Func<IrSlot, LoweredValue> Element) OverList(Expression iterable, ListType list)
    {
        var source = lower(iterable).Place;
        var layout = (BoundedLayout)layouts.Of(list);
        var length = ListLength.Of(source, layout);
        return (counter => Below(counter, () =>
        {
            var live = builder.NewWord();
            builder.Emit(new IrLoad(live, length.Place, length.Kind));
            return live;
        }), counter => new LoweredValue(ListLength.ElementAt(source, layout, counter), list.Element));
    }

    private LoweredValue Declare(LoopVariable variable)
    {
        var type = program.Stored.Of(variable);
        return locals[variable] = new LoweredValue(IrPlace.Of(builder.NewSlot(type, $"{scope.Prefix}{variable.Name.Text}")), type);
    }

    /// <summary>
    /// The loop: <paramref name="goesOn"/> tests the counter at the head, a <paramref name="bound"/> guards the
    /// iteration past it, <paramref name="enter"/> starts an iteration before the counter counts it, and
    /// <paramref name="body"/> runs it.
    /// </summary>
    private void Loop(Func<IrSlot, IrSlot> goesOn, Int128? bound, Action<IrSlot> enter, Action body)
    {
        var head = builder.NewLabel(Head);
        var start = builder.NewLabel(Body);
        var exit = builder.NewLabel(Exit);
        var guard = bound is null ? start : builder.NewLabel(Guard);

        var counter = builder.Constant(0);
        builder.Seal(new IrJump(head));

        builder.Start(head);
        builder.Seal(new IrBranch(goesOn(counter), guard, exit));
        if (bound is { } most)
        {
            Bounded(guard, counter, most, start);
        }

        builder.Start(start);
        enter(counter);
        builder.Emit(new IrLeaf(FloorLeaves.Add, builder.WordType, counter, counter, builder.Constant(1)));
        body();
        builder.Seal(new IrJump(head));

        builder.Start(exit);
    }

    /// <summary>
    /// The block at <paramref name="guard"/>: it enters <paramref name="start"/> while the counter lies below
    /// <paramref name="bound"/>, and raises once it does not.
    /// </summary>
    private void Bounded(IrLabel guard, IrSlot counter, Int128 bound, IrLabel start)
    {
        var exceeded = builder.NewLabel(Exceeded);
        builder.Start(guard);
        builder.Seal(new IrBranch(Below(counter, () => builder.Constant(bound)), start, exceeded));

        builder.Start(exceeded);
        builder.Seal(new IrRaise(IrRaiseKind.IterationBoundExceeded));
    }

    /// <summary>A word that holds whether <paramref name="counter"/> lies below the word <paramref name="limit"/> makes.</summary>
    private IrSlot Below(IrSlot counter, Func<IrSlot> limit)
    {
        var holds = builder.NewWord();
        builder.Emit(new IrLeaf(FloorLeaves.SignedLess, builder.WordType, holds, counter, limit()));
        return holds;
    }
}
