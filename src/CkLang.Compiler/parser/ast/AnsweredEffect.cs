using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// The effect a function of a provider of several effects answers an operation of, written before the function's name:
/// `File::` of `fn File::remove(path: String) -> …`.
/// </summary>
public sealed class AnsweredEffect(SourceText file, Token effect, Token separator) : Node(file)
{
    public Token Effect { get; } = effect;

    public Token Separator { get; } = separator;

    public override object?[] Parts() => [Effect, Separator];
}
