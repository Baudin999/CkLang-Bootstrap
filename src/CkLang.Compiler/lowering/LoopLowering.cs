using CkLang.Compiler.Checker;
using CkLang.Compiler.Ir;
using CkLang.Compiler.Layout;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// Lowers every loop to the one shape of `while&lt;N&gt;`: a head that tests whether the loop goes on, a guard that
/// counts the iterations and raises before iteration N+1 begins, and the body. A `for` over a list goes on while its
/// counter lies below the live length, and N is the capacity; over a known N it goes on while the counter lies below
/// N. Each iteration first copies its element, and the counter as its index, into the loop's variables, which take
/// slots named in the instance <paramref name="scope"/> stands in and join <paramref name="locals"/>. A comprehension
/// is such a loop that appends the element of each iteration its filter keeps to its destination. Expressions lower
/// through <paramref name="lower"/>, statements through <paramref name="statements"/>, and a body whose value is
/// unused through <paramref name="valueless"/>; its owner hands them in.
/// </summary>
public sealed class LoopLowering(IrBuilder builder, Words words, Layouts layouts, LiteralWriter literals, ListAppends appends,
    CheckedProgram program, CallScope scope, Dictionary<Node, LoweredValue> locals, Func<Expression, LoweredValue> lower,
    Action<IEnumerable<Statement>> statements, Action<Block> valueless)
{
    private const string Head = "while_head";
    private const string Guard = "while_guard";
    private const string Exceeded = "while_exceeded";
    private const string Body = "while_body";
    private const string Exit = "while_exit";
    private const string Keep = "for_keep";
    private const string Next = "for_next";

    public void While(WhileStatement loop) =>
        Loop(_ => words.AsWord(lower(loop.Condition)), program.Bounds.Of(loop), _ => { }, () => valueless(loop.Body));

    public void For(ForStatement loop) => Over(loop.Clause, () => valueless(loop.Body));

    /// <summary>
    /// Writes <paramref name="comprehension"/> into <paramref name="target"/>, a list of <paramref name="type"/>: its
    /// length is zero, and each kept iteration appends its element. The capacity holds every iteration, as the checker
    /// made sure.
    /// </summary>
    public void Comprehend(IrPlace target, ListType type, ComprehensionExpression comprehension)
    {
        var length = ListLength.Of(target, (BoundedLayout)layouts.Of(type));
        builder.Emit(new IrStoreConst(length.Place, 0, length.Kind));
        Over(comprehension.Clause, () => Kept(comprehension.Filter, () =>
        {
            statements(comprehension.Body.Statements);
            appends.Append(target, type, at => literals.WriteInto(at, type.Element, comprehension.Body.Tail!));
        }));
    }

    /// <summary><paramref name="write"/>, run only when <paramref name="filter"/> holds, or always without one.</summary>
    private void Kept(Expression? filter, Action write)
    {
        if (filter is null)
        {
            write();
            return;
        }

        var keep = builder.NewLabel(Keep);
        var next = builder.NewLabel(Next);
        builder.Seal(new IrBranch(words.AsWord(lower(filter)), keep, next));
        builder.Start(keep);
        write();
        builder.Seal(new IrJump(next));
        builder.Start(next);
    }

    /// <summary>The loop of a `for` clause: its variables, how it goes on, and the element of each iteration.</summary>
    private void Over(ForClause clause, Action body)
    {
        var bound = program.Bounds.Of(clause);
        var (goesOn, element) = program.Types.Of(clause.Iterable) is ListType list
            ? OverList(clause.Iterable, list)
            : OverRange(bound);
        var value = Declare(clause.Value);
        var index = clause.Index is { } variable ? Declare(variable) : null;
        Loop(goesOn, bound, counter =>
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
        }), counter => new LoweredValue(source.Plus(layout.ItemsOffset).Scaled(counter, layout.Stride), list.Element));
    }

    private LoweredValue Declare(LoopVariable variable)
    {
        var type = program.Stored.Of(variable);
        return locals[variable] = new LoweredValue(IrPlace.Of(builder.NewSlot(type, $"{scope.Prefix}{variable.Name.Text}")), type);
    }

    /// <summary>
    /// The loop: <paramref name="goesOn"/> tests the counter at the head, <paramref name="enter"/> starts an iteration
    /// before the counter counts it, and <paramref name="body"/> runs it.
    /// </summary>
    private void Loop(Func<IrSlot, IrSlot> goesOn, Int128 bound, Action<IrSlot> enter, Action body)
    {
        var head = builder.NewLabel(Head);
        var guard = builder.NewLabel(Guard);
        var exceeded = builder.NewLabel(Exceeded);
        var start = builder.NewLabel(Body);
        var exit = builder.NewLabel(Exit);

        var counter = builder.Constant(0);
        builder.Seal(new IrJump(head));

        builder.Start(head);
        builder.Seal(new IrBranch(goesOn(counter), guard, exit));

        builder.Start(guard);
        builder.Seal(new IrBranch(Below(counter, () => builder.Constant(bound)), start, exceeded));

        builder.Start(exceeded);
        builder.Seal(new IrRaise(IrRaiseKind.IterationBoundExceeded));

        builder.Start(start);
        enter(counter);
        builder.Emit(new IrLeaf(FloorLeaves.Add, builder.WordType, counter, counter, builder.Constant(1)));
        body();
        builder.Seal(new IrJump(head));

        builder.Start(exit);
    }

    /// <summary>A word that holds whether <paramref name="counter"/> lies below the word <paramref name="limit"/> makes.</summary>
    private IrSlot Below(IrSlot counter, Func<IrSlot> limit)
    {
        var holds = builder.NewWord();
        builder.Emit(new IrLeaf(FloorLeaves.SignedLess, builder.WordType, holds, counter, limit()));
        return holds;
    }
}
