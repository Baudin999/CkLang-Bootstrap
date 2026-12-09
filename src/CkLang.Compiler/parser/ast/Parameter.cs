using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One parameter, `a: T` of a function, `T` and `size: Size` of a generic declaration or `name: T` of a record, and
/// the comma after it when one follows. A generic parameter may leave its type out. A function's parameter may be
/// `mut a: T`, which writes the place its call passes.
/// </summary>
public sealed class Parameter(SourceText file, Token? mut, Token name, Token? colon, TypeRef? type, Token? comma) : Node(file), ISeparated
{
    /// <summary>The `mut` of a function's parameter that writes the place its call passes, or null.</summary>
    public Token? Mut { get; } = mut;

    public Token Name { get; } = name;

    public Token? Colon { get; } = colon;

    public TypeRef? Type { get; } = type;

    public Token? Comma { get; } = comma;

    /// <summary>Whether it is `_`, which binds a value no code reads.</summary>
    public bool Discarded => Name.Text == Syntax.Discard;

    public override IEnumerable<object?> Parts() => [Mut, Name, Colon, Type, Comma];
}
