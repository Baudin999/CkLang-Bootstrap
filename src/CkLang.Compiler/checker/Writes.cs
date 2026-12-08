using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the place a `mut … with` writes. Its root must be a `let mut` of the scope read now: not a name a lambda
/// captures, which it reads and never writes, and not a parameter, which is read only. The write may not move a place
/// a construct around it holds. A `for` visits exactly the slots filled when it starts, so its body may not write the
/// list it walks: a plain `for` reads it, and a `mut for` changes it only through its element. A write of one slot,
/// `mut xs[i] with v`, holds xs while v runs, and an append holds xs while its elements run: a write of the held list
/// whole, or of anything holding it, would change its shape while it is used, while a write of one element keeps it.
/// A match arm whose names bind its subject's place holds each name the subject reads. A write spelled `target = value`
/// lies in an imperative region, and a region `mut p { … }` writes p and its paths alone. A region and a `mut for`
/// that write nothing are refused, as a `let mut` no write changes is. <see cref="Writing"/> checks the name a write
/// writes and notes each slot on its path as a place, which answers its element and no Option; the checker then types
/// the place, and <see cref="RequireUnheld"/> checks it, so the refusals fire in one order.
/// </summary>
public sealed class Writes(CheckerState state)
{
    /// <summary>The declaration of each name a write wrote, so a `let mut` no write targets is refused.</summary>
    private readonly HashSet<HirNode> _changed = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each `let mut` of the function whose body is read, in source order.</summary>
    private readonly List<Marked> _declared = [];

    /// <summary>Each slot a write names, which is a place and no read: it answers its element, never an Option.</summary>
    private readonly HashSet<HirIndex> _places = new(ReferenceEqualityComparer.Instance);

    /// <summary>Each `mut for` some write in its body writes through its element, so its `mut` changes something.</summary>
    private readonly HashSet<HirOver> _walksChanged = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// Each region some write in its body changes, so its `mut` changes something: any write for `mut { … }`, and a
    /// write of p or a path of it for `mut p { … }`, which promises that p changes.
    /// </summary>
    private readonly HashSet<HirRegion> _regionsChanged = new(ReferenceEqualityComparer.Instance);

    /// <summary>
    /// The checks of a write of <paramref name="place"/> that come before the place is read: its root is a `let mut` the
    /// write may change, and each slot on its path is a place and no read. Answers the name the write writes.
    /// </summary>
    public HirName Writing(HirExpression place)
    {
        var root = WrittenName(place);
        Writable(root);
        Changed(root, place);
        RequireLimited(root);
        Placed(place);
        return root;
    }

    /// <summary>Notes each slot on the path of <paramref name="place"/>, which a write names, as a place, not a read.</summary>
    public void Placed(HirExpression place)
    {
        foreach (var slot in Places.Chain(place).OfType<HirIndex>())
        {
            _places.Add(slot);
        }
    }

    /// <summary>Whether <paramref name="slot"/> is a place a write names, which answers its element, not a read.</summary>
    public bool IsPlace(HirIndex slot) => _places.Contains(slot);

    /// <summary>
    /// The name a write of <paramref name="place"/> writes: its root, or, when the root is the element a `mut for` walks,
    /// the name the list it walks is rooted in, since the element is written where it lies, whole or by a path.
    /// </summary>
    public HirName WrittenName(HirExpression place)
    {
        var root = Places.Root(place, state.Sink);
        return Named.LoopVariable(Named.Of(root, state.Phase)) is { } element && state.Read(element.Walks) is { } list ? list : root;
    }

    /// <summary>Refuses <paramref name="root"/> unless it is a `let mut` of this scope, which a write may write.</summary>
    public void Writable(HirName root)
    {
        if (Named.Constant(root) is not null)
        {
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` is a constant, which no write changes",
                $"Bind a copy with `let mut {root.Name.Text}: T = {root.Name.Text};` and write that.", ErrorCodes.WriteToConstant);
        }

        RequireOwn(root);
        RequireNotLoopVariable(root);
        if (Named.StateField(Named.Of(root, state.Phase)) is { } field)
        {
            RequireMutable(root, Refuse.Usable(state.Read(field.Stored)));
            return;
        }

        RequireMutable(root, state.Scopes.Narrowed(state.Program.StoredOf(Named.Local(Named.Of(root, state.Phase)) ?? throw new ReportedRefusal())));
    }

    /// <summary>
    /// Notes that a write of <paramref name="place"/> writes <paramref name="root"/> or a path of it, and so changes each
    /// free region around, each region `mut p { … }` around whose p it writes, and each `mut for` around whose element
    /// the place lies inside.
    /// </summary>
    private void Changed(HirName root, HirExpression place)
    {
        _changed.Add(Declared(root));
        foreach (var region in state.Scopes.Regions)
        {
            if (region.Limit is null || Places.Same(state.Phase, region.Limit, root))
            {
                _regionsChanged.Add(region);
            }
        }

        var element = Element(place);
        foreach (var over in state.Scopes.Walks)
        {
            if (Inside(element, over))
            {
                _walksChanged.Add(over);
            }
        }
    }

    /// <summary>The element of a `mut for` around that <paramref name="place"/> is rooted in, or null.</summary>
    private HirOver? Element(HirExpression place) =>
        Named.LoopVariable(Named.Of(Places.Root(place, state.Sink), state.Phase)) is { } variable
            ? state.Scopes.Walks.FirstOrDefault(over => over.Value == variable)
            : null;

    /// <summary>
    /// Whether <paramref name="element"/>, the `mut for` whose element a place is rooted in, is <paramref name="over"/>
    /// or walks a list inside over's element, so a write of the place writes inside one slot of the list over walks.
    /// </summary>
    private bool Inside(HirOver? element, HirOver over) => element is not null && (element == over || Inside(Element(element.Iterable), over));

    /// <summary>Refuses <paramref name="over"/>, a `mut for` whose body is read whole, when no write in it changes its element.</summary>
    public void RequireChanged(HirOver over)
    {
        if (!_walksChanged.Contains(over))
        {
            var (element, list) = (over.Value.Name.Text, Spans.Text(over.Iterable));
            throw Refuse.At(state.Sink, over.Span, over.Mut!, $"this `mut for` is marked mut but never changes `{element}`",
                $"Drop the `mut`, as in `for {element} in {list} {{ … }}`, or write `{element}` where it should change.", ErrorCodes.MutNeverChanged);
        }
    }

    /// <summary>
    /// Refuses <paramref name="region"/>, whose body is read whole, when no write in it changes anything for `mut { … }`,
    /// or p for `mut p { … }`.
    /// </summary>
    public void RequireChanged(HirRegion region)
    {
        if (_regionsChanged.Contains(region))
        {
            return;
        }

        if (region.Limit is { } limit)
        {
            throw Refuse.At(state.Sink, region.Span, $"this region `mut {limit.Name.Text} {{ … }}` is marked mut but never writes `{limit.Name.Text}`",
                $"Drop the region and keep its statements, or write `{limit.Name.Text}` or a path of it where it should change.", ErrorCodes.MutNeverChanged);
        }

        throw Refuse.At(state.Sink, region.Span, "this `mut { … }` block is marked mut but never changes anything",
            "Drop the `mut { … }` and keep its statements, or write a `let mut` where it should change.", ErrorCodes.MutNeverChanged);
    }

    /// <summary>Opens the body of a function, whose `let mut`s are noted as the checker reads them.</summary>
    public void Enter() => _declared.Clear();

    /// <summary>Notes <paramref name="let"/>, read in source order, when it is a `let mut`, which a write must change.</summary>
    public void Declared(HirLet let)
    {
        if (let.Mut is { } mut)
        {
            _declared.Add(new Marked(let.Binding, let.Span, mut, let.Binding.Name));
        }
    }

    /// <summary>The node that declares what <paramref name="root"/>, a written name, names: a local, or a field of a mock's state.</summary>
    private HirNode Declared(HirName root)
    {
        var declaring = Named.Declaring(Named.Of(root, state.Phase));
        if (declaring is null)
        {
            throw new InvalidOperationException($"compiler bug: `{root.Name.Text}` is written, and names no local and no field of a mock");
        }

        return declaring;
    }

    /// <summary>
    /// Refuses the first `let mut` of the function's body, read whole already, that no write changes.
    /// </summary>
    public void RequireChanged() => RequireChanged(_declared);

    /// <summary>
    /// Refuses the first `let mut` of <paramref name="fields"/>, a mock's or an actor's state, whose functions are read
    /// whole already, that no write changes.
    /// </summary>
    public void RequireChanged(IReadOnlyList<HirStateField> fields)
    {
        var marked = new List<Marked>();
        foreach (var field in fields)
        {
            if (field.Mut is { } mut)
            {
                marked.Add(new Marked(field, field.Span, mut, field.Name));
            }
        }

        RequireChanged(marked);
    }

    /// <summary>
    /// Refuses the first of <paramref name="marked"/>, each a `let mut` of a body or of a mock, that no write changes.
    /// </summary>
    private void RequireChanged(IEnumerable<Marked> marked)
    {
        if (marked.FirstOrDefault(each => !_changed.Contains(each.Declares)) is { } unchanged)
        {
            var name = unchanged.Name.Text;
            throw Refuse.At(state.Sink, unchanged.Span, unchanged.Mut, $"`{name}` is marked mut but never changed",
                $"Drop the `mut`, as in `let {name}: … = …;`, or write `{name}` where it should change.", ErrorCodes.MutNeverChanged);
        }
    }

    /// <summary>
    /// A `let mut`, of a body or of a mock's state: the node that declares what it names, where it is written, its
    /// `mut` and its name.
    /// </summary>
    private sealed record Marked(HirNode Declares, HirSpan Span, Token Mut, Token Name);

    /// <summary>Refuses a write of <paramref name="root"/> where it is a name the lambda around captures, or a parameter.</summary>
    private void RequireOwn(HirName root)
    {
        var written = Refuse.Resolved(root.Symbol.Value);
        if (state.Scopes.Fenced is { } lambda && lambda.Captures.Value.Contains(written))
        {
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` lies outside this lambda, which reads the scope around it and never writes it",
                "Write it outside the lambda, or bind a `let mut` in the lambda's body.", ErrorCodes.WriteToCaptured);
        }

        if (written is ParameterSymbol)
        {
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` is a parameter, so `mut … with` cannot write it; a parameter is read only",
                "Build the new value in a `let mut` local of this function and return it.", ErrorCodes.WriteToParameter);
        }
    }

    /// <summary>
    /// Refuses a write of <paramref name="root"/> where it is a `for`'s variable: a plain `for` binds a copy of each
    /// element, and an index or a count is the loop's own. A `mut for`'s element is written as the list it walks.
    /// </summary>
    private void RequireNotLoopVariable(HirName root)
    {
        if (Named.LoopVariable(Named.Of(root, state.Phase)) is not null)
        {
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` is a variable of a `for`, which reads it and never writes it",
                "Write `mut for` to write each element where it lies, or bind a `let mut` copy in the body.", ErrorCodes.WriteToLoopVariable);
        }
    }

    /// <summary>Refuses a write of <paramref name="root"/>, of type <paramref name="declared"/>, unless it is a `let mut`.</summary>
    private void RequireMutable(HirName root, CkType declared)
    {
        if (!Named.Mutable(Named.Of(root, state.Phase)))
        {
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` is not declared `mut`, so `mut … with` cannot write it",
                $"Declare it as `let mut {root.Name.Text}: {declared} = ...;`.", ErrorCodes.WriteToImmutable);
        }
    }

    /// <summary>Refuses <paramref name="write"/> where it is spelled `target = value` outside an imperative region.</summary>
    public void RequireRegion(HirWriting write)
    {
        if (write.Assigned is not { } assigned || state.Scopes.InRegion)
        {
            return;
        }

        throw Refuse.At(state.Sink, write.Span, assigned, "`target = value` assigns only inside an imperative region, `mut { … }`",
            $"Write `mut {Spans.Text(write.Target)} with value;`, or put the assignment in a `mut {{ … }}` block.",
            ErrorCodes.AssignOutsideRegion);
    }

    /// <summary>
    /// Refuses <paramref name="call"/>, which writes its receiver where it lies, as `xs.append(ys)` does, outside a
    /// region: the call answers a value, so it is no write of its own, and the region says that it writes.
    /// <see cref="RequireLimited"/> holds the region to <paramref name="root"/>, the receiver's root.
    /// </summary>
    public void RequireRegion(HirCall call, HirName root)
    {
        if (state.Scopes.InRegion)
        {
            return;
        }

        var name = root.Name.Text;
        throw Refuse.At(state.Sink, call, $"`{Spans.Text(call)}` writes `{name}` where it lies, so it stands in a region that writes it",
            $"Write it inside `mut {name} {{ … }}`, and match what it answers, as in `mut {name} {{ match {Spans.Text(call)} {{ … }} }}`.",
            ErrorCodes.WriteCallOutsideRegion);
    }

    /// <summary>
    /// Refuses a write of <paramref name="root"/> inside a region `mut p { … }` unless it writes p or a path of p, or a
    /// local declared inside the region, which the limit leaves free.
    /// </summary>
    private void RequireLimited(HirName root)
    {
        if (Excluding(root) is { } limit)
        {
            throw Refuse.At(state.Sink, root, $"this region `mut {limit.Name.Text} {{ … }}` writes only `{limit.Name.Text}` and its paths, so it cannot write `{root.Name.Text}`",
                $"Write `{root.Name.Text}` outside the region, or in a `mut {{ … }}` block, which may write any `let mut` in scope.",
                ErrorCodes.WriteOutsideLimit);
        }
    }

    /// <summary>The name the innermost region around that may not write <paramref name="root"/> limits its writes to, or null.</summary>
    private HirName? Excluding(HirName root)
    {
        var declared = Declared(root).Span;
        return state.Scopes.Limited.FirstOrDefault(region => !region.Body.Span.Holds(declared) && !Places.Same(state.Phase, region.Limit!, root))?.Limit;
    }

    /// <summary>Whether a region around the scope read now, `mut p { … }`, limits its writes to <paramref name="place"/>, the name `p`.</summary>
    public bool LimitedTo(HirExpression place) => state.Scopes.Limited.Any(region => Places.Same(state.Phase, region.Limit!, place));

    /// <summary>Refuses a write of <paramref name="place"/>, whose root is <paramref name="root"/>, that would move a held place.</summary>
    public void RequireUnheld(HirExpression place, HirName root)
    {
        RequireNotWalked(place);
        RequireNotHeld(place);
        RequireNotMatched(root);
    }

    /// <summary>
    /// Refuses a write of <paramref name="place"/> where it writes the list a `for` around walks, a slot of it or a place
    /// holding it, unless the place lies inside the element of a `mut for` that walks it: a loop visits exactly the
    /// slots filled when it starts, and nothing its body does changes them. A plain `for` reads the list it walks, and a
    /// `mut for` changes it only through its element, so an append, a clear, a replacement or a write of another slot
    /// is refused in either.
    /// </summary>
    private void RequireNotWalked(HirExpression place)
    {
        var element = Element(place);
        if (state.Scopes.Walks.FirstOrDefault(over => !Inside(element, over) && Overlaps(place, over.Iterable)) is not { } walking)
        {
            return;
        }

        var list = Spans.Text(walking.Iterable);
        var written = Spans.Text(place);
        var variable = walking.Value.Name.Text;
        if (walking.Mut is null)
        {
            throw Refuse.At(state.Sink, place,
                $"`{list}` is the list this `for` walks, which reads it and never writes it, so its body cannot write `{written}`",
                $"Write `mut for {variable} in {list} {{ {variable} = …; }}` to change each element where it lies, or write `{list}` after the loop.",
                ErrorCodes.WriteToWalked);
        }

        throw Refuse.At(state.Sink, place,
            $"`{list}` is the list this `mut for` walks, which changes it only through `{variable}`, so its body cannot write `{written}`",
            $"Write `{variable}` to change the element where it lies, and write `{list}` after the loop, as in `mut {list} with …;`.",
            ErrorCodes.WriteToWalked);
    }

    /// <summary>
    /// Whether a write of <paramref name="place"/> may write <paramref name="list"/>: the place is the list, holds it or
    /// lies in it, or lies inside the element of a `mut for` whose list may. A slot at an index the compiler does not
    /// know may be any slot.
    /// </summary>
    private bool Overlaps(HirExpression place, HirExpression list)
    {
        if (Holds(place, list) || Holds(list, place))
        {
            return true;
        }

        return Element(place) is { } walking && Overlaps(walking.Iterable, list);
    }

    /// <summary>Refuses a write of the whole of a list a write of one of its slots or an append holds, or of anything holding it.</summary>
    private void RequireNotHeld(HirExpression place)
    {
        if (state.Scopes.Held.FirstOrDefault(held => Holds(place, held)) is { } list)
        {
            throw Refuse.At(state.Sink, place,
                $"`{Spans.Text(list)}` is the list this value is written into, so the value cannot write `{Spans.Text(place)}` whole: an append or a replacement would change the list's shape while the write uses it",
                "Write the list before or after this write, or overwrite one element by its index, as in `mut xs[i] with v;`.",
                ErrorCodes.WriteToWritten);
        }
    }

    /// <summary>
    /// Refuses a write of <paramref name="root"/> where it is a name a match subject reads and an arm's names bind
    /// that subject's place: an arm binds the place, not a copy, so the write would move what they read.
    /// </summary>
    private void RequireNotMatched(HirName root)
    {
        if (state.Scopes.Matched.Any(read => Places.Same(state.Phase, read, root)))
        {
            throw Refuse.At(state.Sink, root,
                $"`{root.Name.Text}` is read by the subject of the match around this arm, whose names bind the subject's place, so the arm cannot write it",
                $"Bind what the arm needs with `let` first, or write `{root.Name.Text}` after the match.",
                ErrorCodes.WriteToMatched);
        }
    }

    /// <summary>
    /// Whether <paramref name="place"/> may be <paramref name="part"/> or a place that holds it. A slot at an index
    /// the compiler does not know may be any slot, so the write is refused.
    /// </summary>
    private bool Holds(HirExpression place, HirExpression part) =>
        Places.Chain(part).Any(outer => Places.Same(state.Phase, place, outer, (slot, twin) => Slots(slot, twin) != false));

    /// <summary>Whether two slots are one, as the indexes the compiler knows of them say; null when it knows either not.</summary>
    private bool? Slots(HirIndex slot, HirIndex twin) =>
        slot.Index.Accept(state.Known) is { } at && twin.Index.Accept(state.Known) is { } other ? at == other : null;
}
