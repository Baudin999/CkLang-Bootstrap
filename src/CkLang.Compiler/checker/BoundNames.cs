using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Every name the checker bound as it read, the stdlib's included, with the name its declaration writes: a value, a
/// callee, a type, a trait, a variant and the data type its path names, a field, an effect and its operation, a guard's
/// type parameter, a method a trait declares, and each name a parameter, a `let`, a loop or a pattern declares, which
/// binds itself. A module has no declaration the checker reads, so a name of one is noted with the module's name. It
/// notes what each lambda captures too: each local it reads from outside its fence, and each one a `with mut` in it
/// writes. It exists for the agreement leg alone, which holds the resolver to it, and dies with the AST checker.
/// </summary>
public sealed class BoundNames
{
    private readonly List<(Token Use, Token Declaration)> _declarations = [];
    private readonly List<(Token Use, string Module)> _modules = [];
    private readonly List<(LambdaExpression Lambda, Token Declaration)> _captures = [];
    private readonly List<LambdaExpression> _read = [];
    private readonly List<Token> _capturedWrites = [];
    private readonly HashSet<Token> _settled = new(ReferenceEqualityComparer.Instance);
    private readonly HashSet<string> _variants = new(StringComparer.Ordinal);

    /// <summary>Each name bound to a declaration, in the order the checker bound it.</summary>
    public IReadOnlyList<(Token Use, Token Declaration)> Declarations => _declarations;

    /// <summary>Each name bound to a module, by the module's name.</summary>
    public IReadOnlyList<(Token Use, string Module)> Modules => _modules;

    /// <summary>Each name of <see cref="Declarations"/> the scope settles alone, with no type read, which the resolver may not leave open.</summary>
    public IReadOnlySet<Token> Settled => _settled;

    /// <summary>Each local a lambda reads from outside its fence, by the name its declaration writes, in the order read.</summary>
    public IReadOnlyList<(LambdaExpression Lambda, Token Declaration)> Captures => _captures;

    /// <summary>Each lambda whose body the checker read whole, so <see cref="Captures"/> holds all it captures.</summary>
    public IReadOnlyList<LambdaExpression> ReadWhole => _read;

    /// <summary>Each name a `with mut` writes that the innermost lambda around it captures, which the checker refuses.</summary>
    public IReadOnlyList<Token> CapturedWrites => _capturedWrites;

    public void Note(Token use, Token declaration) => _declarations.Add((use, declaration));

    /// <summary>Notes <paramref name="use"/> bound to <paramref name="declaration"/> by the scope alone, as `add` of `trait.add(a, b)`.</summary>
    public void Settle(Token use, Token declaration)
    {
        Note(use, declaration);
        _settled.Add(use);
    }

    /// <summary>Notes <paramref name="use"/> bound to <paramref name="declaration"/>, a function, a parameter, a `let`, a loop variable or a variant.</summary>
    public void Note(Token use, Node declaration) => Note(use, Name(declaration));

    /// <summary>Notes the name of each variant of <paramref name="data"/>, every data type the checker reads.</summary>
    public void Variants(IEnumerable<DataDecl> data) => _variants.UnionWith(data.SelectMany(union => union.Variants).Select(variant => variant.Name.Text));

    /// <summary>
    /// Notes <paramref name="use"/>, a bare name, bound by the scope to <paramref name="declaration"/>, a local or a
    /// function: settled by the scope alone when no variant bears its name; else only the type expected settles it.
    /// </summary>
    public void Scoped(Token use, Token declaration)
    {
        if (_variants.Contains(use.Text))
        {
            Note(use, declaration);
        }
        else
        {
            Settle(use, declaration);
        }
    }

    /// <summary><see cref="Scoped(Token, Token)"/> of a local's or a function's declaration.</summary>
    public void Scoped(Token use, Node declaration) => Scoped(use, Name(declaration));

    /// <summary>Notes <paramref name="declaration"/>, a local, read by <paramref name="lambda"/> from outside its fence.</summary>
    public void Capture(LambdaExpression lambda, Node declaration) => _captures.Add((lambda, Name(declaration)));

    /// <summary>Notes <paramref name="lambda"/> read whole.</summary>
    public void Whole(LambdaExpression lambda) => _read.Add(lambda);

    /// <summary>Notes <paramref name="root"/>, written by a `with mut` though the innermost lambda around it captures it.</summary>
    public void CapturedWrite(Token root) => _capturedWrites.Add(root);

    /// <summary>The name <paramref name="declaration"/> writes: a function, a parameter, a `let`, a loop variable or a variant.</summary>
    private static Token Name(Node declaration) => declaration switch
    {
        FnDecl fn => fn.Name,
        Parameter parameter => parameter.Name,
        LetStatement let => let.Name,
        LoopVariable variable => variable.Name,
        RecordDecl variant => variant.Name,
        { } other => throw new InvalidOperationException($"the checker bound a name to `{other}`, which declares no name"),
    };

    /// <summary>Notes <paramref name="declared"/>, a name a declaration writes, bound to itself.</summary>
    public void Declare(Token declared) => Settle(declared, declared);

    public void Module(Token use, string module) => _modules.Add((use, module));
}
