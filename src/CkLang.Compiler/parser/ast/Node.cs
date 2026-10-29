using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// The shared body of every node. A node lists its parts, tokens and child nodes, in source order. From that one list
/// come its tokens, its children, its span and its text. <see cref="Source"/> is the exact text the node spans, and
/// <see cref="ToString"/> rebuilds that text from the tree: the round trip is exact.
/// </summary>
public abstract class Node(SourceText file)
{
    private SourceId? _id;

    public SourceText File { get; } = file;

    /// <summary>The place of <see cref="Span"/>, which a diagnostic and every later layer name it by.</summary>
    public SourceId Id => _id ??= File.Place(Span);

    public string Source => File.Slice(FullSpan);

    /// <summary>The span from the first token's leading trivia to the end of the last token.</summary>
    public TextSpan FullSpan
    {
        get
        {
            var tokens = Tokens().ToList();
            return TextSpan.Cover(tokens[0].FullSpan, tokens[^1].FullSpan);
        }
    }

    /// <summary>The span without the leading trivia, the part a diagnostic points at.</summary>
    public TextSpan Span => TextSpan.Cover(Tokens().First().Span, Tokens().Last().Span);

    public IEnumerable<Token> Tokens() =>
        Parts().SelectMany(part => part is Node node ? node.Tokens() : part is Token token ? [token] : []);

    public override string ToString() => string.Concat(Tokens().Select(token => token.ToString()));

    /// <summary>The node's tokens and child nodes in source order. A missing optional part is null.</summary>
    public abstract IEnumerable<object?> Parts();
}
