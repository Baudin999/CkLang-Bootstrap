using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// One argument inside `&lt;…&gt;`, a type, an integer size or a size computed from sizes, and the comma after it, when
/// one follows. A named one writes the part of the type it gives before a colon, as `size: n` of `String&lt;size: n&gt;`,
/// and a part a trait declares may be written through its trait, as `Foo::x: n`. An impl writes the value it fixes for
/// each field of its trait in the same form, as `bar: 3` of `impl Foo&lt;Point&gt; { bar: 3 }`.
/// </summary>
public sealed class TypeArgument(SourceText file, Token? trait, Token? separator, Token? part, Token? colon, ArgumentRef value, Token? comma)
    : Node(file), ISeparated
{
    /// <summary>The trait a part is written through, `Foo` of `Foo::x: n`; null for a part written bare and for an argument given by its position.</summary>
    public Token? Trait { get; } = trait;

    /// <summary>The `::` after <see cref="Trait"/>, when one is written.</summary>
    public Token? Separator { get; } = separator;

    /// <summary>The name of the part it gives, `size` of `size: n`; null for an argument given by its position.</summary>
    public Token? Part { get; } = part;

    public Token? Colon { get; } = colon;

    public ArgumentRef Value { get; } = value;

    /// <summary>The type the argument is; null for a size.</summary>
    public TypeRef? Type => Value as TypeRef;

    public Token? Comma { get; } = comma;

    public override IEnumerable<object?> Parts() => [Trait, Separator, Part, Colon, Value, Comma];
}
