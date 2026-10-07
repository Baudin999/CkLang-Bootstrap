using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>One parsed file: its module header, its items in source order and sorted by kind, and the end-of-file token that carries the trailing trivia.</summary>
public sealed class SourceFile(SourceText file, ModuleDecl module, IReadOnlyList<Item> items, Token endOfFile)
    : Node(file)
{
    public ModuleDecl Module { get; } = module;

    public IReadOnlyList<Item> Items { get; } = items;

    public ItemKinds Kinds { get; } = new(items);

    public Token EndOfFile { get; } = endOfFile;

    public override IEnumerable<object?> Parts() => [Module, .. Items, EndOfFile];
}
