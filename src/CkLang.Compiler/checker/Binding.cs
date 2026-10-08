using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What an expression names: the bare name it is, and the declaration that name refers to, a function, a parameter or a
/// `let`. Both are null for any other expression, and the declaration is null for a name that refers to none. While
/// the checker reads, <see cref="Scopes"/> looks the name up in the scopes open then; afterwards the names table the
/// checker noted answers. The checker asks here what a name refers to, and nowhere else.
/// </summary>
public readonly record struct Binding(NameExpression? Name, Node? Declaration)
{
    /// <summary>What <paramref name="expression"/> names, its declaration found by <paramref name="lookup"/>.</summary>
    public static Binding Of(Expression expression, Func<NameExpression, Node?> lookup) =>
        expression is NameExpression name ? new(name, lookup(name)) : default;

    public FnDecl? Function => Declaration as FnDecl;

    public Parameter? Parameter => Declaration as Parameter;

    /// <summary>The `let` the name refers to, with `mut` or without, or null.</summary>
    public LetStatement? Let => Declaration as LetStatement;

    /// <summary>Whether the name refers to a `let mut`, which `with mut` writes.</summary>
    public bool Mutable => Let is { Mut: not null };

    /// <summary>
    /// The declaration when its value never changes in its scope, a parameter or a `let` without `mut`, which a test of
    /// the name narrows; else null.
    /// </summary>
    public Node? Fixed => Parameter ?? (Node?)(Let is { Mut: null } let ? let : null);

    /// <summary>The value a `let` without `mut` holds at every read of the name, or null.</summary>
    public Expression? Held => Let is { Mut: null } let ? let.Value : null;
}
