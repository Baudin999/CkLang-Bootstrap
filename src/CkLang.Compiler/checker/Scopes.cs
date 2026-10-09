using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Nested name scopes, innermost first on lookup. A name is declared by a `let`, a parameter or a function of the
/// module, the outermost scope. Only the checker resolves a name; it records each name's declaration, and every later
/// phase reads that record. A lambda's scope is fenced: it reads the scopes around it, which it captures. Each local
/// declaration and each lambda is noted in <paramref name="owners"/> with the function it is written in, which
/// lowering names it by.
/// </summary>
public sealed class Scopes(NodeTable<Node, FnDecl> owners)
{
    private readonly Stack<Scope> _stack = new();

    /// <summary>The function whose body is read, or null while the checker reads anything else, such as a constant.</summary>
    public FnDecl? Caller => _stack.TryPeek(out var scope) ? scope.Caller : null;

    /// <summary>False inside a branch its known condition never takes, whose calls are no call sites.</summary>
    public bool Live => !_stack.TryPeek(out var scope) || scope.Live;

    /// <summary>
    /// Each type parameter the tests around the scope read now narrow to one member, replaced by it; null where none does.
    /// </summary>
    public Substitution? NarrowedTypes => Narrowing.Types;

    /// <summary>What the tests around the scope read now tell of its subjects.</summary>
    public Narrowing Narrowing => _stack.TryPeek(out var scope) ? scope.Narrowing : Narrowing.None;

    /// <summary>
    /// Refuses a `with mut` of <paramref name="target"/>, whose root is <paramref name="root"/>, that would move a place
    /// a construct around the scope read now holds. A `for` holds the list it iterates: a write of it whole, or of
    /// anything holding it, as an append is, would leave the iteration's depth unknown, while a write of one element,
    /// `xs[i] with mut v`, keeps it. A match arm whose names bind its subject's place holds each name the subject reads.
    /// <paramref name="names"/> answers what each name refers to, and <paramref name="known"/> each index the compiler
    /// knows: a slot at an index it does not know may be any slot.
    /// </summary>
    public void RequireWritable(Expression target, NameExpression root, NodeTable<NameExpression, Node> names, KnownValues known)
    {
        var iterated = _stack.Reverse().Select(scope => scope.Iterated).OfType<Expression>()
            .FirstOrDefault(iterable => Places.Chain(iterable).Any(outer => Places.Same(names, target, outer, (slot, twin) =>
                slot.Index.Accept(known) is not { } at || twin.Index.Accept(known) is not { } other || at == other)));
        if (iterated is not null)
        {
            throw new DiagnosticException(target.File, target.Span,
                $"`{iterated.File.Slice(iterated.Span)}` is the list a `for` iterates, so the loop cannot write `{target.File.Slice(target.Span)}` whole: an append or a replacement would leave the iteration's depth unknown",
                "Write the new elements into another list, or overwrite one element by its index, as in `xs[i] with mut v;`.",
                code: ErrorCodes.AppendToIterated);
        }

        if (_stack.Any(scope => scope.Matched?.Any(read => Places.Same(names, read, root)) == true))
        {
            throw new DiagnosticException(root.File, root.Span,
                $"`{root.Name.Text}` is read by the subject of the match around this arm, whose names bind the subject's place, so the arm cannot write it",
                $"Bind what the arm needs with `let` first, or write `{root.Name.Text}` after the match.",
                code: ErrorCodes.WriteToMatched);
        }
    }

    /// <summary>Opens a scope inside the one read now; one that is not <paramref name="live"/> holds no call site.</summary>
    public void Push(bool live = true) => _stack.Push(new(Caller, Live && live, Narrowing));

    /// <summary>
    /// Opens the scope of a match arm whose names bind the place of <paramref name="subject"/>, so a write of a name
    /// that place reads would move them.
    /// </summary>
    public void Match(Expression subject) =>
        _stack.Push(new(Caller, Live, Narrowing, Matched: Places.Reads(subject).ToList()));

    /// <summary>Opens the scope of the parameters of <paramref name="fn"/>, whose body it holds.</summary>
    public void Enter(FnDecl fn) => _stack.Push(new(fn, Live, Narrowing));

    /// <summary>Opens the fenced scope of the parameters of <paramref name="lambda"/>, written in the function read now.</summary>
    public void Fence(LambdaExpression lambda)
    {
        owners.Note(lambda, Caller!);
        _stack.Push(new(Caller, Live, Narrowing, Fenced: true));
    }

    /// <summary>Opens the scope of a `for`'s variables, which iterates <paramref name="iterable"/>.</summary>
    public void Iterate(Expression iterable) => _stack.Push(new(Caller, Live, Narrowing, Iterated: iterable));

    public void Pop() => _stack.Pop();

    /// <summary>Whether <paramref name="name"/> is declared outside the innermost lambda, which captures it.</summary>
    public bool Captures(NameExpression name)
    {
        foreach (var scope in _stack)
        {
            if (scope.Names.ContainsKey(name.Name.Text))
            {
                return false;
            }

            if (scope.Fenced)
            {
                return true;
            }
        }

        return false;
    }

    /// <summary>Binds <paramref name="name"/> in the innermost scope; a declaration in a function's body is noted with that function.</summary>
    public void Bind(Token name, Node declaration)
    {
        if (Caller is { } function)
        {
            owners.Note(declaration, function);
        }

        _stack.Peek().Names[name.Text] = declaration;
    }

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

    /// <summary>What <paramref name="name"/> names, or the error that it refers to no declaration.</summary>
    public Binding Find(NameExpression name) => Required(new(name, Lookup(name)));

    /// <summary>The name <paramref name="named"/>, or the error that it refers to no declaration.</summary>
    public static Binding Required(Binding named) =>
        named is { Name: { } name, Declaration: null }
            ? throw new DiagnosticException(name.File, name.Span, $"`{name.Name.Text}` is not bound here",
                "Bind it with `let` before this use.")
            : named;

    /// <summary>What <paramref name="expression"/> names in the scopes open now.</summary>
    public Binding Bound(Expression expression) => Binding.Of(expression, Lookup);

    /// <summary>The declaration a name refers to, or null when it refers to none.</summary>
    private Node? Lookup(NameExpression name)
    {
        foreach (var scope in _stack)
        {
            if (scope.Names.TryGetValue(name.Name.Text, out var declaration))
            {
                return declaration;
            }
        }

        return null;
    }

    /// <summary>One scope: the names it declares, and what holds where it is read.</summary>
    private sealed record Scope(FnDecl? Caller, bool Live, Narrowing Narrowing, bool Fenced = false,
        Expression? Iterated = null, IReadOnlyList<NameExpression>? Matched = null)
    {
        public Dictionary<string, Node> Names { get; } = new(StringComparer.Ordinal);
    }
}
