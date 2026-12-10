using System.Diagnostics;
using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the statements of a body: a `let` binds its value at its type, a write and a field update write a place
/// <see cref="Writes"/> lets them write, a call stands as a statement only where it answers Unit, a region and a loop
/// answer no value, and a comprehension's body yields one element of the list it writes. An `if` and a `match` that
/// stand as statements are <see cref="Choices"/> whose value is unused.
/// </summary>
public sealed class Statements(CheckerState state, TypeChecker checker, Writes writes, ForLoops loops, Bounds bounds, Choices choices)
{
    private const string BodyWithoutValue = "this body ends without a value, and a comprehension writes one element per iteration";

    /// <summary>The element type each comprehension around the statement read now yields, the innermost on top.</summary>
    private readonly Stack<Yielding> _yields = new();

    /// <summary>
    /// A `let` binds its value at the type it writes, or, where it writes none, at its value's own type, forward only:
    /// `let p = 12%` is the Percent the claim on `%` makes it. A `let mut` is noted, since a write must change it.
    /// </summary>
    public bool Let(HirLet let)
    {
        writes.Declared(let);
        var binding = let.Binding;
        if (binding.Type is null)
        {
            var own = Refuse.Usable(binding.Value.Accept(checker));
            state.Write(binding.Stored, own);
            return true;
        }

        var type = checker.Written.ResolveStored(binding.Type);
        checker.Expect(binding.Value, type);
        state.Write(binding.Stored, type);
        return true;
    }

    /// <summary>
    /// What an await's send answers and the ticket that answer holds, which the checker already read: each bound at the
    /// type its desugaring writes, which that answer and its ticket are. The ticket is a copy, which lies in no list.
    /// </summary>
    public void Bind(HirAwait awaited)
    {
        var asked = awaited.Asked;
        writes.Declared(asked);
        var answered = asked.Binding.Type
            ?? throw new InvalidOperationException("compiler bug: what an await's send answers is bound without the type its desugaring writes");
        state.Write(asked.Binding.Stored, checker.Written.ResolveStored(answered));

        var ticket = awaited.Ticket;
        var held = ticket.Type
            ?? throw new InvalidOperationException("compiler bug: an await's ticket is bound without the type its desugaring writes");
        state.Write(ticket.Stored, checker.Written.ResolveStored(held));
        state.Write(ticket.LiesIn, null);
    }

    /// <summary>`mut target with value;` and `target = value;` write a value of the place's type into a place a write may write.</summary>
    public bool Write(HirWrite write)
    {
        var target = Place(write);
        Holding(write.Target, () => checker.Expect(write.Value, target));
        return true;
    }

    /// <summary>
    /// A call or a pipe written as a statement answers Unit: its result is no value to drop, so any other type is refused,
    /// a chain that could still answer another side among them.
    /// </summary>
    public bool CallStatement(HirCallStatement statement)
    {
        var performed = statement.Performed;
        var type = Refuse.Usable(performed.Accept(checker));
        if (type is UnitType)
        {
            return true;
        }

        var text = Spans.Text(performed);
        throw Refuse.At(state.Sink, performed, $"`{text};` answers {type}, and a call stands as a statement only where it answers Unit",
            DroppedHelp(performed, type, text), ErrorCodes.CallStatementDropsValue);
    }

    /// <summary>
    /// How to keep the <paramref name="type"/> that <paramref name="performed"/>, a call or a pipe written
    /// <paramref name="text"/>, answers where a statement would drop it: bind it, and when it is a call of a method of a
    /// `let mut` name and the type that name's, write it into that name, as `mut xs with xs.m(..);` does, whichever the
    /// method.
    /// </summary>
    private string DroppedHelp(HirExpression performed, CkType type, string text)
    {
        var bound = $"Bind the value with `let result: {type.Source} = {text};`, or use it.";
        if (performed is not HirCall { Callee: HirField { Target: HirName receiver } })
        {
            return bound;
        }

        if (!Named.Mutable(Named.Of(receiver, state.Phase)))
        {
            return bound;
        }

        if (state.Program.Read(receiver.Type) != type)
        {
            return bound;
        }

        return $"{bound} The method answers a new `{receiver.Name.Text}`, so to change `{receiver.Name.Text}` write `mut {receiver.Name.Text} with {text};`.";
    }

    /// <summary>
    /// `mut p with { a: x, b: y };` writes those fields of the record p in place, each value of its field's type.
    /// </summary>
    public bool Update(HirUpdate update)
    {
        var target = Place(update);
        var record = state.Program.Records.RecordOf(target);
        if (record is null)
        {
            throw Refuse.At(state.Sink, update.Target,
                $"this is {target}, and a field list writes fields of a record", "Write the whole value instead, as in `mut x with v;`.",
                ErrorCodes.UpdateOfNoRecord);
        }

        Holding(update.Target, () => ExpectFields(update, target, record));
        return true;
    }

    /// <summary>Each field <paramref name="update"/> writes is one <paramref name="record"/> declares, and its value fits the field's type.</summary>
    private void ExpectFields(HirUpdate update, CkType target, CheckedRecord record)
    {
        foreach (var field in update.Fields)
        {
            Refuse.Resolved(field.Symbol.Value);
            var found = record.Field(field.Name.Text);
            if (found is null)
            {
                throw Refuse.At(state.Sink, field.Span, field.Name,
                    $"{target} has no field `{field.Name.Text}`", "Write a field the record declares.", ErrorCodes.UpdateOfNoField);
            }

            checker.Expect(field.Value, found.Type);
        }
    }

    /// <summary>
    /// Runs <paramref name="check"/>, the check of what a write of <paramref name="place"/> writes. A write of one slot
    /// of a list holds the list while its values run, so a value cannot change its shape. A read of a slot in the value
    /// answers an Option, as every read of a slot does.
    /// </summary>
    private void Holding(HirExpression place, Action check)
    {
        if (Places.ListOf(place) is not { } list)
        {
            check();
            return;
        }

        state.Scopes.Hold(list);
        check();
        state.Scopes.Pop();
    }

    /// <summary>
    /// The type of the place <paramref name="write"/> writes, once a write spelled `target = value` lies in a region and
    /// the name it writes is a `let mut` of this scope that no construct around holds: the name's refusals fire before
    /// the place is typed, and the held place's after.
    /// </summary>
    private CkType Place(HirWriting write)
    {
        writes.RequireRegion(write);
        var place = write.Target;
        var root = writes.Writing(place);
        state.Write(write.Root, root);
        var target = Refuse.Usable(place.Accept(checker));
        writes.RequireUnheld(place, root);
        return target;
    }

    /// <summary>
    /// An imperative region: its body, whose every write is checked as `mut … with` is, answers no value. The one name
    /// `mut p { … }` limits it to is a `let mut` of this scope, and every write in the body writes it or a path of it.
    /// A region whose body writes nothing is refused, as a `let mut` that never changes is.
    /// </summary>
    public bool Region(HirRegion region)
    {
        if (region.Limit is { } limit)
        {
            writes.Writable(limit);
            limit.Accept(checker);
        }

        state.Scopes.Region(region);
        choices.Valueless(region.Body);
        state.Scopes.Pop();
        writes.RequireChanged(region);
        return true;
    }

    /// <summary>A `while` holds a Bool and the most passes it takes; a `for` opens its variables' scope; neither body answers a value.</summary>
    public bool Loop(HirLoop loop)
    {
        if (loop.Head is HirWhile head)
        {
            state.Write(head.Most, bounds.Passes(head.Bound));
            choices.RequireTruth(head.Condition);
            choices.Valueless(loop.Body);
            return true;
        }

        var over = (HirOver)loop.Head;
        Enter(over);
        choices.Valueless(loop.Body);
        state.Scopes.Pop();
        if (over.Mut is not null)
        {
            writes.RequireChanged(over);
        }

        return true;
    }

    /// <summary>A comprehension's body yields one element of the list it writes, of its element type.</summary>
    public bool Yield(HirYield yield)
    {
        var yielding = _yields.Peek();
        if (yield.Value is not { } value)
        {
            throw Refuse.At(state.Sink, yield.Span, BodyWithoutValue, "End it with an expression, without a `;`.", ErrorCodes.BlockWithoutValue);
        }

        if (yielding.Element is { } element)
        {
            checker.Expect(value, element);
        }
        else
        {
            yielding.Element = Refuse.Usable(value.Accept(checker));
        }

        return true;
    }

    /// <summary>An `if` that stands as a statement answers no value.</summary>
    public bool IfStatement(HirIfStatement statement)
    {
        choices.Valueless(statement.If);
        return true;
    }

    /// <summary>A `match` that stands as a statement answers no value.</summary>
    public bool MatchStatement(HirMatchStatement statement)
    {
        choices.Valueless(statement.Match);
        return true;
    }

    /// <summary>
    /// Opens the scope of a `for`, its iterable typed first, and answers the most iterations it takes, a number or a
    /// value parameter.
    /// </summary>
    private CkType Enter(HirOver over)
    {
        var iterable = Refuse.Usable(over.Iterable.Accept(checker));
        HirName? walked = null;
        if (over.Mut is not null)
        {
            walked = Walked(over);
        }

        return loops.Enter(over, iterable, walked, bounds.Counting(over.Iterable));
    }

    /// <summary>
    /// The name a write of the element of the `mut for` <paramref name="over"/> writes, once the list it walks is a place
    /// a write may write, a `let mut` list or a path of one, since its element names a slot of it where it lies.
    /// </summary>
    private HirName Walked(HirOver over)
    {
        if (Places.Chain(over.Iterable).Last() is not HirName)
        {
            throw Refuse.At(state.Sink, over.Iterable,
                $"a `mut for` writes each element where it lies, and `{Spans.Text(over.Iterable)}` is no place a write may write",
                "Walk a `let mut` list or a path of one, as in `mut for n in xs { … }`, or drop the `mut`.", ErrorCodes.MutForWalksNoPlace);
        }

        var root = writes.WrittenName(over.Iterable);
        writes.Writable(root);
        return root;
    }

    /// <summary>
    /// A comprehension: its loop's body yields each element it writes, under its filter's `if`, which is a Bool, a known
    /// false making the body's calls no call sites, and an `is` test narrowing the body as it narrows an `if`. A slot
    /// that gives <paramref name="element"/> has each yield fitted to it; with none, the element is the type the yield
    /// has. It answers that element and the most elements the comprehension writes, at most one per iteration: the
    /// capacity of the list it iterates, a number or a value parameter.
    /// </summary>
    public (CkType Element, CkType Bound) Comprehend(HirCollect comprehension, CkType? element)
    {
        var over = (HirOver)comprehension.Loop.Head;
        var bound = Enter(over);
        var yielding = new Yielding { Element = element };
        _yields.Push(yielding);
        choices.Open(comprehension.Loop.Body);
        state.Scopes.Pop();
        _yields.Pop();
        state.Scopes.Pop();
        return (yielding.Element ?? throw new UnreachableException("a comprehension's body yields no element"), bound);
    }

    /// <summary>The element type a comprehension's yields are held to, which the body's yield sets when no slot gave it.</summary>
    private sealed class Yielding
    {
        public CkType? Element { get; set; }
    }
}
