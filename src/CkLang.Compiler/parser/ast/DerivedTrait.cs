using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>A trait a `derive(…)` names, `Add` of `derive(Add, Sub)`, with the comma after it.</summary>
public sealed class DerivedTrait(SourceText file, Token name, Token? comma) : Node(file), ISeparated
{
    public Token Name { get; } = name;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Name, Comma];
}
