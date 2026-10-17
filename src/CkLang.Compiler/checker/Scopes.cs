using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What holds where the checker reads, innermost first: the function whose body it reads, whether the code runs at all,
/// what the tests around tell of their subjects, each list a construct around holds, each name a match subject around
/// reads while an arm binds its place, each imperative region around and the name it may limit its writes to, and each
/// lambda around, whose captures the resolver settled. The resolver
/// settled what every name refers to; a scope here binds no name.
/// </summary>
public sealed class Scopes
{
    private readonly Stack<Scope> _stack = new();

    /// <summary>The function whose body is read, or null while the checker reads anything else, such as a constant.</summary>
    public HirFn? Caller => _stack.TryPeek(out var scope) ? scope.Caller : null;

    /// <summary>False inside a branch its known condition never takes, whose calls are no call sites.</summary>
    public bool Live => !_stack.TryPeek(out var scope) || scope.Live;

    /// <summary>
    /// Each type parameter the tests around the scope read now narrow to one member, replaced by it; null where none does.
    /// </summary>
    public Substitution? NarrowedTypes => Narrowing.Types;

    /// <summary>What the tests around the scope read now tell of its subjects.</summary>
    public Narrowing Narrowing => _stack.TryPeek(out var scope) ? scope.Narrowing : Narrowing.None;

    /// <summary>Each list a construct around the scope read now holds, the outermost first.</summary>
    public IEnumerable<HeldList> Held =>
        _stack.Reverse().Where(scope => scope.Held is not null).Select(scope => scope.Held!);

    /// <summary>Each name a match subject around the scope read now reads, while an arm binds its place.</summary>
    public IEnumerable<HirName> Matched =>
        _stack.Where(scope => scope.Matched is not null).SelectMany(scope => scope.Matched!);

    /// <summary>Whether the scope read now lies in an imperative region, out to the innermost lambda, where `target = value` writes.</summary>
    public bool InRegion => Regions.Any();

    /// <summary>Each region `mut p { … }` around the scope read now that limits its writes to a name, out to the innermost lambda.</summary>
    public IEnumerable<HirRegion> Limited => Regions.Select(region => region.Region).OfType<HirRegion>().Where(region => region.Limit is not null);

    /// <summary>The `mut for` around the scope read now whose element <paramref name="variable"/> names, or null.</summary>
    public HirOver? Walking(HirLoopVariable variable) => Regions.Select(region => region.Over).FirstOrDefault(over => over?.Value == variable);

    /// <summary>Each imperative region around the scope read now, out to the innermost lambda, whose body lies in none.</summary>
    private IEnumerable<RegionScope> Regions => _stack.TakeWhile(scope => scope.Fenced is null).Select(scope => scope.Region).OfType<RegionScope>();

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

    /// <summary>Opens the scope of the body of <paramref name="fn"/>.</summary>
    public void Enter(HirFn fn) => _stack.Push(new(fn, Live, Narrowing));

    /// <summary>Opens the fenced scope of <paramref name="lambda"/>, written in the function read now.</summary>
    public void Fence(HirLambda lambda) => _stack.Push(new(Caller, Live, Narrowing, Fenced: lambda));

    /// <summary>
    /// Opens the scope of the variables of <paramref name="over"/>, which holds the list it walks, or, for a `mut for`,
    /// holds nothing and is an imperative region.
    /// </summary>
    public void Iterate(HirOver over) => _stack.Push(over.Mut is null
        ? new(Caller, Live, Narrowing, Held: new(over.Iterable, Iterated: true))
        : new(Caller, Live, Narrowing, Region: new(null, over)));

    /// <summary>Opens the scope of the value a write of one slot of <paramref name="list"/> writes.</summary>
    public void Hold(HirExpression list) => _stack.Push(new(Caller, Live, Narrowing, Held: new(list, Iterated: false)));

    /// <summary>Opens the scope of the imperative region <paramref name="region"/>, `mut { … }` or `mut p { … }`.</summary>
    public void Region(HirRegion region) => _stack.Push(new(Caller, Live, Narrowing, Region: new(region, null)));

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
        HeldList? Held = null, IReadOnlyList<HirName>? Matched = null, RegionScope? Region = null);

    /// <summary>An imperative region: a <paramref name="Region"/>, `mut { … }` or `mut p { … }`, or the body of the `mut for` <paramref name="Over"/>.</summary>
    private sealed record RegionScope(HirRegion? Region, HirOver? Over);

    /// <summary>
    /// A list whose shape may not change while a construct uses it: one a `for` iterates when <paramref name="Iterated"/>,
    /// and else one a write of one of its slots writes into while its value runs.
    /// </summary>
    public sealed record HeldList(HirExpression List, bool Iterated);
}
