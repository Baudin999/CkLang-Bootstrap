using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// Every name the checker bound as it read, the stdlib's included, with the name its declaration writes: a value, a
/// callee, a type, a trait, a variant and the data type its path names, a field, an effect and its operation, a guard's
/// type parameter, a method a trait declares, and each name a parameter, a `let`, a loop or a pattern declares, which
/// binds itself. A module has no declaration the checker reads, so a name of one is noted with the module's name. It
/// exists for the agreement leg alone, which holds the resolver to it, and dies with the AST checker.
/// </summary>
public sealed class BoundNames
{
    private readonly List<(Token Use, Token Declaration)> _declarations = [];
    private readonly List<(Token Use, string Module)> _modules = [];

    /// <summary>Each name bound to a declaration, in the order the checker bound it.</summary>
    public IReadOnlyList<(Token Use, Token Declaration)> Declarations => _declarations;

    /// <summary>Each name bound to a module, by the module's name.</summary>
    public IReadOnlyList<(Token Use, string Module)> Modules => _modules;

    public void Note(Token use, Token declaration) => _declarations.Add((use, declaration));

    /// <summary>Notes <paramref name="use"/> bound to <paramref name="declaration"/>, a function, a parameter, a `let`, a loop variable or a variant.</summary>
    public void Note(Token use, Node declaration) => Note(use, declaration switch
    {
        FnDecl fn => fn.Name,
        Parameter parameter => parameter.Name,
        LetStatement let => let.Name,
        LoopVariable variable => variable.Name,
        RecordDecl variant => variant.Name,
        { } other => throw new InvalidOperationException($"the checker bound a name to `{other}`, which declares no name"),
    });

    /// <summary>Notes <paramref name="declared"/>, a name a declaration writes, bound to itself.</summary>
    public void Declare(Token declared) => Note(declared, declared);

    public void Module(Token use, string module) => _modules.Add((use, module));
}
