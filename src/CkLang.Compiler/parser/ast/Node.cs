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
    public TextSpan FullSpan => TextSpan.Cover(FirstToken().FullSpan, LastToken().FullSpan);

    /// <summary>The span without the leading trivia, the part a diagnostic points at.</summary>
    public TextSpan Span => TextSpan.Cover(FirstToken().Span, LastToken().Span);

    public IEnumerable<Token> Tokens() =>
        Parts().SelectMany(part => part is Node node ? node.Tokens() : part is Token token ? [token] : []);

    public override string ToString() => string.Concat(Tokens().Select(token => token.ToString()));

    /// <summary>The node's tokens and child nodes in source order. A missing optional part is null.</summary>
    public abstract IEnumerable<object?> Parts();

    /// <summary>The node's first token, found down the first part that has one, without walking the rest.</summary>
    private Token FirstToken() => EdgeToken(this, first: true) ?? throw NoTokens();

    /// <summary>The node's last token, found down the last part that has one, without walking the rest.</summary>
    private Token LastToken() => EdgeToken(this, first: false) ?? throw NoTokens();

    /// <summary>
    /// The node's last token other than <paramref name="skipped"/>, one of its own parts, as the comma after an item of a
    /// list: found down the last other part that has one, without walking the rest.
    /// </summary>
    public Token LastTokenOtherThan(Token skipped)
    {
        foreach (var part in Parts().Reverse())
        {
            if (part is Token token && token != skipped)
            {
                return token;
            }

            if (part is Node child)
            {
                var found = EdgeToken(child, first: false);
                if (found is not null)
                {
                    return found;
                }
            }
        }

        throw NoTokens();
    }

    /// <summary>The first token under <paramref name="node"/>, or its last when not <paramref name="first"/>; null when it has none.</summary>
    private static Token? EdgeToken(Node node, bool first)
    {
        var parts = first ? node.Parts() : node.Parts().Reverse();
        foreach (var part in parts)
        {
            if (part is Token token)
            {
                return token;
            }

            if (part is Node child)
            {
                var found = EdgeToken(child, first);
                if (found is not null)
                {
                    return found;
                }
            }
        }

        return null;
    }

    private InvalidOperationException NoTokens() => new($"compiler bug: a {GetType().Name} spans no token");
}
