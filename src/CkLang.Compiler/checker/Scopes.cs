using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What holds where the checker reads, innermost first: the function whose body it reads, whether the code is dead,
/// what the tests around tell of their subjects, each list a write of one of its slots or an append holds while its
/// values run, each `for` around and the list it walks, each name a match subject around reads while an arm binds its
/// place, each arm of a `mut match` around and the slot it binds where it lies, each imperative region around and the
/// name it may limit its writes to, and each lambda around, whose captures the resolver settled. The resolver settled
/// what every name refers to; a scope here binds no name.
/// </summary>
public sealed class Scopes
{
    private readonly Stack<Scope> _stack = new();

    /// <summary>The function whose body is read, or null while the checker reads anything else, such as a constant.</summary>
    public HirFn? Caller => _stack.TryPeek(out var scope) ? scope.Caller : null;

    /// <summary>False inside dead code, as <see cref="KnownValues"/> decides it: its calls are no call sites.</summary>
    public bool Live => !_stack.TryPeek(out var scope) || scope.Live;

    /// <summary>
    /// Each type parameter the tests around the scope read now narrow to one member, replaced by it; null where none does.
    /// </summary>
    public Substitution? NarrowedTypes => Narrowing.Types;

    /// <summary>
    /// <paramref name="type"/> with each type parameter the type arms open now narrow replaced by its member, or
    /// <paramref name="type"/> itself outside every type arm.
    /// </summary>
    public CkType Narrowed(CkType type) => NarrowedTypes is { } narrowing ? type.Accept(narrowing) : type;

    /// <summary>What the tests around the scope read now tell of its subjects.</summary>
    public Narrowing Narrowing => _stack.TryPeek(out var scope) ? scope.Narrowing : Narrowing.None;

    /// <summary>
    /// Each list a write of one of its slots or an append around the scope read now holds while its values run, the
    /// outermost first.
    /// </summary>
    public IEnumerable<HirExpression> Held =>
        _stack.Reverse().Where(scope => scope.Held is not null).Select(scope => scope.Held!);

    /// <summary>
    /// Each name a match subject around the scope read now reads, while an arm binds its place, with the slot the arm
    /// binds where it lies when it is an arm of a `mut match`, which the arm writes through, or null.
    /// </summary>
    public IEnumerable<(HirName Read, HirBindingPattern? Slot)> Matched =>
        _stack.Where(scope => scope.Matched is not null).SelectMany(scope => scope.Matched!.Select(read => (read, scope.Arm?.Slot)));

    /// <summary>
    /// Whether the scope read now lies in an imperative region, `mut { … }`, `mut p { … }`, the body of a `mut for` or
    /// an arm of a `mut match`, out to the innermost lambda, where `target = value` writes.
    /// </summary>
    public bool InRegion => Regions.Any() || Walks.Any(over => over.Mut is not null) || Unfenced.Any(scope => scope.Arm is not null);

    /// <summary>
    /// Each name bound to a slot of a list around the scope read now, out to the innermost lambda, the innermost first,
    /// with the list it lies in: the element of each `for`, and the slot each arm of a `mut match` binds.
    /// </summary>
    public IEnumerable<(HirNode Element, HirExpression List)> Elements
    {
        get
        {
            foreach (var scope in Unfenced)
            {
                if (scope.Over is { } over)
                {
                    yield return (over.Value, over.Iterable);
                }

                if (scope.Arm is { Slot: { } slot } arm)
                {
                    yield return (slot, arm.List);
                }
            }
        }
    }

    /// <summary>Each region `mut { … }` or `mut p { … }` around the scope read now, out to the innermost lambda.</summary>
    public IEnumerable<HirRegion> Regions => Unfenced.Select(scope => scope.Region).OfType<HirRegion>();

    /// <summary>Each region `mut p { … }` around the scope read now that limits its writes to a name, out to the innermost lambda.</summary>
    public IEnumerable<HirRegion> Limited => Regions.Where(region => region.Limit is not null);

    /// <summary>Each `for` and `mut for` around the scope read now, out to the innermost lambda, the innermost first.</summary>
    public IEnumerable<HirOver> Walks => Unfenced.Select(scope => scope.Over).OfType<HirOver>();

    /// <summary>Each scope around the scope read now, out to the innermost lambda, whose body lies in none of them.</summary>
    private IEnumerable<Scope> Unfenced => _stack.TakeWhile(scope => scope.Fenced is null);

    /// <summary>The innermost lambda around the scope read now, or null.</summary>
    public HirLambda? Fenced => _stack.FirstOrDefault(scope => scope.Fenced is not null)?.Fenced;

    /// <summary>Opens a scope inside the one read now; one that is not <paramref name="live"/> holds no call site.</summary>
    public void Push(bool live = true) => _stack.Push(new(Caller, Live && live, Narrowing));

    /// <summary>
    /// Opens the scope of a match arm whose names bind the place of <paramref name="subject"/>, so a write of a name
    /// that place reads would move them.
    /// </summary>
    public void Match(HirExpression subject) =>
        _stack.Push(new(Caller, Live, Narrowing, Matched: Places.Reads(subject).ToList()));

    /// <summary>
    /// Opens the scope of an arm of a `mut match` on a slot of <paramref name="list"/>, which is an imperative region. An
    /// arm that binds <paramref name="slot"/>, the filled slot where it lies, holds <paramref name="root"/>, the name the
    /// list is rooted in, which the arm writes through the slot alone; the arm of an empty slot binds nothing.
    /// </summary>
    public void MatchSlot(HirExpression list, HirName root, HirBindingPattern? slot)
    {
        IReadOnlyList<HirName>? matched = null;
        if (slot is not null)
        {
            matched = [root];
        }

        _stack.Push(new(Caller, Live, Narrowing, Matched: matched, Arm: new SlotArm(list, slot)));
    }

    /// <summary>Opens the scope of the body of <paramref name="fn"/>.</summary>
    public void Enter(HirFn fn) => _stack.Push(new(fn, Live, Narrowing));

    /// <summary>Opens the fenced scope of <paramref name="lambda"/>, written in the function read now.</summary>
    public void Fence(HirLambda lambda) => _stack.Push(new(Caller, Live, Narrowing, Fenced: lambda));

    /// <summary>
    /// Opens the scope of the variables of <paramref name="over"/>, which walks its list; the body of a `mut for` is an
    /// imperative region too.
    /// </summary>
    public void Iterate(HirOver over) => _stack.Push(new(Caller, Live, Narrowing, Over: over));

    /// <summary>
    /// Opens the scope of the values that run while <paramref name="list"/> is held: the value a write of one of its
    /// slots writes, or the elements an append to it adds.
    /// </summary>
    public void Hold(HirExpression list) => _stack.Push(new(Caller, Live, Narrowing, Held: list));

    /// <summary>Opens the scope of the imperative region <paramref name="region"/>, `mut { … }` or `mut p { … }`.</summary>
    public void Region(HirRegion region) => _stack.Push(new(Caller, Live, Narrowing, Region: region));

    /// <summary>Closes the innermost scope.</summary>
    public void Pop() => _stack.Pop();

    /// <summary>
    /// Rules out <paramref name="cases"/> of <paramref name="subject"/>, a guarded type parameter or a value's
    /// declaration, in the innermost scope and every scope it opens: in the else of `if s is P`, s is not P. A type
    /// parameter <paramref name="only"/> names is that type.
    /// </summary>
    public void RuleOut(object subject, IEnumerable<object> cases, CkType? only)
    {
        var scope = _stack.Pop();
        _stack.Push(scope with { Narrowing = scope.Narrowing.RuleOut(subject, cases, only) });
    }

    /// <summary>Notes <paramref name="test"/> around the innermost scope and every scope it opens.</summary>
    public void Assume(TypeTest test)
    {
        var scope = _stack.Pop();
        _stack.Push(scope with { Narrowing = scope.Narrowing.Assume(test) });
    }

    /// <summary>The cases of <paramref name="subject"/> the tests around the scope read now rule out.</summary>
    public IReadOnlySet<object> RuledOut(object subject) => Narrowing.RuledOut(subject);

    /// <summary>One scope: what holds where it is read.</summary>
    private sealed record Scope(HirFn? Caller, bool Live, Narrowing Narrowing, HirLambda? Fenced = null,
        HirExpression? Held = null, IReadOnlyList<HirName>? Matched = null, HirRegion? Region = null, HirOver? Over = null,
        SlotArm? Arm = null);

    /// <summary>An arm of a `mut match`: the list whose slot it matches, and the name it binds the filled slot to, or null.</summary>
    private sealed record SlotArm(HirExpression List, HirBindingPattern? Slot);
}
