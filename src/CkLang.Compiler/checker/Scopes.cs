using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Nested name scopes, innermost first on lookup. A name is declared by a `let`, a parameter or a function of the
/// module, the outermost scope. Only the checker resolves a name; it records each name's declaration, and every later
/// phase reads that record. A lambda's scope is fenced: it reads the scopes around it, which it captures. A scope also
/// knows the function whose body holds it, whether its calls are call sites, and the list it iterates. Each local
/// declaration and each lambda is noted in <paramref name="owners"/> with that function, which lowering names it by.
/// </summary>
public sealed class Scopes(NodeTable<Node, FnDecl> owners)
{
    private readonly Stack<Scope> _stack = new();

    /// <summary>The function whose body is read, or null while the checker reads anything else, such as a constant.</summary>
    public FnDecl? Caller => _stack.TryPeek(out var scope) ? scope.Caller : null;

    /// <summary>False inside a branch its known condition never takes, whose calls are no call sites.</summary>
    public bool Live => !_stack.TryPeek(out var scope) || scope.Live;

    /// <summary>Each list a `for` around the scope read now iterates, the outermost first.</summary>
    public IEnumerable<Expression> Iterated =>
        _stack.Reverse().Where(scope => scope.Iterated is not null).Select(scope => scope.Iterated!);

    /// <summary>Opens a scope inside the one read now; one that is not <paramref name="live"/> holds no call site.</summary>
    public void Push(bool live = true) => _stack.Push(new(Caller, Live && live));

    /// <summary>Opens the scope of the parameters of <paramref name="fn"/>, whose body it holds.</summary>
    public void Enter(FnDecl fn) => _stack.Push(new(fn, Live));

    /// <summary>Opens the fenced scope of the parameters of <paramref name="lambda"/>, written in the function read now.</summary>
    public void Fence(LambdaExpression lambda)
    {
        owners.Note(lambda, Caller!);
        _stack.Push(new(Caller, Live, Fenced: true));
    }

    /// <summary>Opens the scope of a `for`'s variables, which iterates <paramref name="iterable"/>.</summary>
    public void Iterate(Expression iterable) => _stack.Push(new(Caller, Live, Iterated: iterable));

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
    /// Narrows <paramref name="declaration"/> to <paramref name="type"/> in the innermost scope: inside the arm
    /// `| i32 =&gt;` of `match t`, `t` is an i32.
    /// </summary>
    public void Narrow(Node declaration, CkType type) => (_stack.Peek().Narrowed ??= new(ReferenceEqualityComparer.Instance))[declaration] = type;

    /// <summary>The type the innermost arm around the scope read now narrows <paramref name="declaration"/> to, or null.</summary>
    public CkType? Narrowed(Node declaration) =>
        _stack.Select(scope => scope.Narrowed?.GetValueOrDefault(declaration)).FirstOrDefault(type => type is not null);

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

    /// <summary>
    /// One scope: the names it declares, the function whose body holds it, whether its calls are call sites, whether
    /// it is a lambda's, the list it iterates when it is a `for`'s, and the declarations a type arm narrows.
    /// </summary>
    private sealed record Scope(FnDecl? Caller, bool Live, bool Fenced = false, Expression? Iterated = null)
    {
        public Dictionary<string, Node> Names { get; } = new(StringComparer.Ordinal);

        public Dictionary<Node, CkType>? Narrowed { get; set; }
    }
}
