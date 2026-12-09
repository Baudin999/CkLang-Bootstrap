using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Checks the place a `mut … with` writes. Its root must be a `let mut` or a mut parameter of the scope read now: not a
/// name a lambda captures, which it reads and never writes, and not a parameter without `mut`, which is read only. A
/// mut parameter writes the place its caller passes, where it lies. The write may not move a place
/// a construct around it holds. A `for` visits exactly the slots filled when it starts, so its body may not write the
/// list it walks: a plain `for` reads it, and a `mut for` changes it only through its element. A `mut match` binds the
/// filled slot of a list where it lies, so the list is a place its block may write, and its arms change it only through
/// that slot. A write of one slot,
/// `mut xs[i] with v`, holds xs while v runs, and an append holds xs while its elements run: a write of the held list
/// whole, or of anything holding it, would change its shape while it is used, while a write of one element keeps it.
/// A match arm whose names bind its subject's place holds each name the subject reads. A write spelled `target = value`
/// lies in an imperative region, and a region `mut p { … }` writes p and its paths alone. A region, a `mut for`, a
/// `mut match` and a mut parameter that write nothing are refused, as a `let mut` no write changes is. <see cref="Writing"/> checks the name a write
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

    /// <summary>
    /// The element of each `mut for` and the slot of each `mut match` some write writes through, so its `mut` changes
    /// something.
    /// </summary>
    private readonly HashSet<HirNode> _elementsChanged = new(ReferenceEqualityComparer.Instance);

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
    /// The name a write of <paramref name="place"/> writes: its root, or, when the root is the element a `mut for` walks
    /// or the slot a `mut match` binds, the name the list it lies in is rooted in, since it is written where it lies,
    /// whole or by a path.
    /// </summary>
    public HirName WrittenName(HirExpression place)
    {
        var root = Places.Root(place, state.Sink);
        if (Named.Element(Named.Of(root, state.Phase)) is { } element && state.Read(element.LiesIn) is { } list)
        {
            return list;
        }

        return root;
    }

    /// <summary>
    /// The name a write of the slot <paramref name="match"/>, a `mut match`, binds writes, once its subject, typed
    /// already, is a slot of a list a write may write, `xs[i]` of a `let mut` list or a path of one, which its block may
    /// write and no construct around holds: the arm binds the filled slot where it lies, so it writes that list.
    /// Answers that name and the list the slot lies in.
    /// </summary>
    public (HirName Root, HirExpression List) MatchedSlot(HirMatch match)
    {
        if (match.Subject is not HirIndex slot || Places.Chain(slot).Last() is not HirName)
        {
            throw Refuse.At(state.Sink, match.Subject,
                $"a `mut match` binds the filled slot of a list where it lies, and `{Spans.Text(match.Subject)}` is no slot of a list a write may write",
                "Match a slot of a `let mut` list or of a path of one, as in `mut match xs[i] { … }`, or drop the `mut`.",
                ErrorCodes.MutMatchNoSlot);
        }

        var root = WrittenName(slot);
        Writable(root);
        RequireLimited(root);
        RequireUnheld(slot, root);
        return (root, slot.Target);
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
    /// free region around, each region `mut p { … }` around whose p it writes, and each `mut for` around whose element,
    /// and each `mut match` around whose slot, the place lies inside.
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

        foreach (var (element, _) in state.Scopes.Elements)
        {
            if (Inside(place, element))
            {
                _elementsChanged.Add(element);
            }
        }
    }

    /// <summary>
    /// The list the root of <paramref name="place"/> lies in, when the root is the element of a `for` around or the slot
    /// a `mut match` around binds; else null.
    /// </summary>
    private HirExpression? LyingIn(HirExpression place)
    {
        var root = Rooted(place);
        foreach (var (element, list) in state.Scopes.Elements)
        {
            if (element == root)
            {
                return list;
            }
        }

        return null;
    }

    /// <summary>
    /// Whether <paramref name="place"/> lies inside <paramref name="element"/>, the element of a `for` or the slot of a
    /// `mut match`: it is rooted in element, or in one that lies in a list inside element, so a write of the place writes
    /// inside the one slot element names.
    /// </summary>
    private bool Inside(HirExpression place, HirNode element)
    {
        if (Rooted(place) == element)
        {
            return true;
        }

        return LyingIn(place) is { } list && Inside(list, element);
    }

    /// <summary>The declaration of the name <paramref name="place"/> is rooted in, or null for a name of no local and no field.</summary>
    private HirNode? Rooted(HirExpression place) => Named.Declaring(Named.Of(Places.Root(place, state.Sink), state.Phase));

    /// <summary>Refuses <paramref name="over"/>, a `mut for` whose body is read whole, when no write in it changes its element.</summary>
    public void RequireChanged(HirOver over)
    {
        if (!_elementsChanged.Contains(over.Value))
        {
            var (element, list) = (over.Value.Name.Text, Spans.Text(over.Iterable));
            throw Refuse.At(state.Sink, over.Span, over.Mut!, $"this `mut for` is marked mut but never changes `{element}`",
                $"Drop the `mut`, as in `for {element} in {list} {{ … }}`, or write `{element}` where it should change.", ErrorCodes.MutNeverChanged);
        }
    }

    /// <summary>
    /// Refuses <paramref name="match"/>, a `mut match` whose arms are read whole, when no write in them changes the slot
    /// <paramref name="slot"/> binds, or when no arm binds one.
    /// </summary>
    public void RequireChanged(HirMatch match, HirBindingPattern? slot)
    {
        if (slot is not null && _elementsChanged.Contains(slot))
        {
            return;
        }

        var subject = Spans.Text(match.Subject);
        throw Refuse.At(state.Sink, match.Span, match.Mut!, $"this `mut match` is marked mut but never changes the slot `{subject}`",
            $"Drop the `mut`, as in `match {subject} {{ … }}`, or write the name `Some(…)` binds where the slot should change.",
            ErrorCodes.MutNeverChanged);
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

    /// <summary>
    /// Opens the body of <paramref name="fn"/>: each of its mut parameters, which a write must change as it must change a
    /// `let mut`, and then each `let mut`, noted as the checker reads it.
    /// </summary>
    public void Enter(HirFn fn)
    {
        _declared.Clear();
        foreach (var parameter in fn.Signature.Parameters.Parameters)
        {
            if (parameter.Mut is { } mut)
            {
                _declared.Add(new Marked(parameter, parameter.Span, mut, parameter.Name, $"{parameter.Name.Text}: …"));
            }
        }
    }

    /// <summary>Notes <paramref name="let"/>, read in source order, when it is a `let mut`, which a write must change.</summary>
    public void Declared(HirLet let)
    {
        if (let.Mut is { } mut)
        {
            _declared.Add(new Marked(let.Binding, let.Span, mut, let.Binding.Name, $"let {let.Binding.Name.Text}: … = …;"));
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
                marked.Add(new Marked(field, field.Span, mut, field.Name, $"let {field.Name.Text}: … = …;"));
            }
        }

        RequireChanged(marked);
    }

    /// <summary>
    /// Refuses the first of <paramref name="marked"/>, each a mut parameter or a `let mut` of a body or of a mock, that
    /// no write changes.
    /// </summary>
    private void RequireChanged(IEnumerable<Marked> marked)
    {
        if (marked.FirstOrDefault(each => !_changed.Contains(each.Declares)) is { } unchanged)
        {
            var name = unchanged.Name.Text;
            throw Refuse.At(state.Sink, unchanged.Span, unchanged.Mut, $"`{name}` is marked mut but never changed",
                $"Drop the `mut`, as in `{unchanged.Dropped}`, or write `{name}` where it should change.", ErrorCodes.MutNeverChanged);
        }
    }

    /// <summary>
    /// A mut parameter, or a `let mut` of a body or of a mock's state: the node that declares what it names, where it is
    /// written, its `mut`, its name, and how it is written without the `mut`.
    /// </summary>
    private sealed record Marked(HirNode Declares, HirSpan Span, Token Mut, Token Name, string Dropped);

    /// <summary>
    /// Refuses a write of <paramref name="root"/> where it is a name the lambda around captures, or a parameter without
    /// `mut`.
    /// </summary>
    private void RequireOwn(HirName root)
    {
        var written = Refuse.Resolved(root.Symbol.Value);
        if (state.Scopes.Fenced is { } lambda && lambda.Captures.Value.Contains(written))
        {
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` lies outside this lambda, which reads the scope around it and never writes it",
                "Write it outside the lambda, or bind a `let mut` in the lambda's body.", ErrorCodes.WriteToCaptured);
        }

        if (written is ParameterSymbol && Named.MutParameter(written) is null)
        {
            var name = root.Name.Text;
            throw Refuse.At(state.Sink, root, $"`{name}` is a parameter, so no write changes it; a parameter is read only unless it is `mut`",
                $"Declare it `mut {name}: …` to write the place its caller passes, or build the new value in a `let mut` local and return it.",
                ErrorCodes.WriteToParameter);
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
            throw Refuse.At(state.Sink, root, $"`{root.Name.Text}` is not declared `mut`, so no write changes it",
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
        RequireNotMatched(place, root);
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
        if (state.Scopes.Walks.FirstOrDefault(over => !Inside(place, over.Value) && Overlaps(place, over.Iterable)) is not { } walking)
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
    /// lies in it, or lies inside the element of a `for` or the slot of a `mut match` whose list may. A slot at an index
    /// the compiler does not know may be any slot.
    /// </summary>
    private bool Overlaps(HirExpression place, HirExpression list)
    {
        if (Holds(place, list) || Holds(list, place))
        {
            return true;
        }

        return LyingIn(place) is { } lying && Overlaps(lying, list);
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
    /// Refuses a write of <paramref name="place"/>, whose root is <paramref name="root"/>, where the name the place is
    /// rooted in or root is a name a match subject reads and an arm's names bind that subject's place: an arm binds the
    /// place, not a copy, so the write would move what they read. The element of a `mut for` and the slot of a `mut match`
    /// are such names of their own, though a write of them writes the list. An arm of a `mut match` writes its list
    /// through the slot it binds, and only so.
    /// </summary>
    private void RequireNotMatched(HirExpression place, HirName root)
    {
        var rooted = Places.Root(place, state.Sink);
        foreach (var (read, slot) in state.Scopes.Matched)
        {
            if (!Places.Same(state.Phase, read, rooted) && !Places.Same(state.Phase, read, root))
            {
                continue;
            }

            if (slot is not null && Inside(place, slot))
            {
                continue;
            }

            throw Refuse.At(state.Sink, rooted,
                $"`{read.Name.Text}` is read by the subject of the match around this arm, whose names bind the subject's place, so the arm cannot write it",
                $"Bind what the arm needs with `let` first, or write `{read.Name.Text}` after the match.",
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
