using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One parameter, `a: T` of a function, `T` and `size: Size` of a generic declaration or `name: T` of a record, and
/// the comma after it when one follows. A generic parameter may leave its type out.
/// </summary>
public sealed class Parameter(SourceText file, Token name, Token? colon, TypeRef? type, Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token? Colon { get; } = colon;

    public TypeRef? Type { get; } = type;

    public Token? Comma { get; } = comma;

    /// <summary>Whether it is `_`, which binds a value no code reads.</summary>
    public bool Discarded => Name.Text == Syntax.Discard;

    public override IEnumerable<object?> Parts() => [Name, Colon, Type, Comma];
}
