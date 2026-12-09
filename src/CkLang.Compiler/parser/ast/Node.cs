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

    /// <summary>The node's first token once <see cref="First"/> found it.</summary>
    private Token? _first;

    /// <summary>The node's last token once <see cref="Last"/> found it.</summary>
    private Token? _last;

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
    public abstract object?[] Parts();

    /// <summary>The node's first token, found down the first part that has one, without walking the rest.</summary>
    private Token FirstToken() => First() ?? throw NoTokens();

    /// <summary>The node's last token, found down the last part that has one, without walking the rest.</summary>
    private Token LastToken() => Last() ?? throw NoTokens();

    /// <summary>
    /// The node's first token, or null when it holds none. A node never changes, so it is found once, and a parent
    /// finds its own through it.
    /// </summary>
    private Token? First() => _first ??= EdgeToken(first: true, skipped: null);

    /// <summary>The node's last token, or null when it holds none, found once as <see cref="First"/> is.</summary>
    private Token? Last() => _last ??= EdgeToken(first: false, skipped: null);

    /// <summary>
    /// The node's last token other than <paramref name="skipped"/>, as the comma after an item of a list, wherever under
    /// the node it stands: found down the last part that has another, without walking the rest.
    /// </summary>
    public Token LastTokenOtherThan(Token skipped) => Edge(first: false, skipped) ?? throw NoTokens();

    /// <summary>
    /// The first token under the node, or its last when not <paramref name="first"/>, other than
    /// <paramref name="skipped"/>; null when it has none. The edge found once answers unless it is the one skipped.
    /// </summary>
    private Token? Edge(bool first, Token? skipped)
    {
        var edge = first ? First() : Last();
        if (edge is null || edge != skipped)
        {
            return edge;
        }

        return EdgeToken(first, skipped);
    }

    /// <summary>
    /// The first token of the node's parts, or its last when not <paramref name="first"/>, other than
    /// <paramref name="skipped"/>, each part that is a node answering through its own <see cref="Edge"/>; null when it
    /// has none.
    /// </summary>
    private Token? EdgeToken(bool first, Token? skipped)
    {
        var parts = Parts();
        for (var seen = 0; seen < parts.Length; seen++)
        {
            var index = first ? seen : parts.Length - 1 - seen;
            if (parts[index] is Token token && token != skipped)
            {
                return token;
            }

            if (parts[index] is Node child && child.Edge(first, skipped) is { } found)
            {
                return found;
            }
        }

        return null;
    }

    private InvalidOperationException NoTokens() => new($"compiler bug: a {GetType().Name} spans no token");
}
