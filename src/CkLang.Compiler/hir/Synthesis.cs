using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// Makes the nodes of code no source writes as it stands, the code an `actor` and the config's `actors: [ … ]` desugar
/// into, each with the one synthetic span <see cref="Span"/>, inside what it is made from, and each token with its
/// text alone.
/// </summary>
public sealed class Synthesis(SourceText file, TextSpan span)
{
    private const string True = "true";
    private const string False = "false";
    private const string Open = "{";

    /// <summary>The span of every node it makes.</summary>
    public HirSpan Span { get; } = Spans.Synthetic(file, span);

    /// <summary>
    /// The state <paramref name="name"/>, an actor's or a mock's, of <paramref name="fields"/>, and the record it is one
    /// object of, which <paramref name="head"/> names and <paramref name="declared"/> lays out, one field for each field
    /// of the state, in its order.
    /// </summary>
    public HirState State(HirSpan head, Token name, IReadOnlyList<HirStateField> fields, IReadOnlyList<HirFieldDecl> declared)
    {
        var typed = new HirTypeHead<HirTypeParameter>(head, name, generics: null);
        var record = new HirRecordDecl(Span, typed, new HirParameterList<HirFieldDecl>(Span, Word(Open), declared));
        return new HirState(Span, name, fields, record);
    }

    /// <summary>A name or a word, as the source would write it here.</summary>
    public Token Word(string text) => new(TokenKind.Identifier, string.Empty, span.Start, text, span);

    public HirName Name(string text) => new(Span, Word(text));

    public HirBool Bool(bool value) => new(Span, Word(value ? True : False));

    public HirInteger Integer(Token literal) => new(Span, sign: null, new Token(TokenKind.Integer, string.Empty, span.Start, literal.Text, span));

    /// <summary>`first == second`, which the operator's trait answers, as a written one is.</summary>
    public HirApply Equal(HirExpression first, HirExpression second) =>
        new(Span, new Token(TokenKind.Punctuation, string.Empty, span.Start, "==", span), first, second);

    /// <summary>`Name&lt;arguments&gt;`, or `Name` alone without them.</summary>
    public HirNamedType Type(string name, IReadOnlyList<HirTypeArgument>? arguments = null) => new(Span, Word(name), arguments);

    public HirSize Size(Token literal) => new(Span, new Token(TokenKind.Integer, string.Empty, span.Start, literal.Text, span));

    public HirPathSegment Segment(string name, IReadOnlyList<HirTypeArgument>? arguments = null) => new(Span, Word(name), arguments);

    /// <summary>`Owner::member(arguments)`, a call through a path of two names.</summary>
    public HirCall Call(HirPathSegment owner, HirPathSegment member, IReadOnlyList<HirExpression> arguments) =>
        new(Span, new HirPath(Span, [owner, member]), arguments);

    /// <summary>`target.method()`, a call of a method on a value.</summary>
    public HirCall Method(HirExpression target, string method) => new(Span, new HirField(Span, target, Word(method)), []);

    public HirBlock Block(IReadOnlyList<HirStatement> statements, HirExpression? tail = null) => new(Span, statements, tail, close: Word("}"));

    public HirIf If(HirExpression condition, HirBlock then, HirBlock otherwise) => new(Span, Word("if"), condition, then, otherwise);

    /// <summary>`if condition { then } else { otherwise }` as a statement, whose branches answer no value.</summary>
    public HirIfStatement When(HirExpression condition, HirBlock then, HirBlock otherwise) => new(If(condition, then, otherwise), ends: false);

    public HirCallStatement Statement(HirCall call) => new(Span, call, writes: null);

    /// <summary>`mut target with value`.</summary>
    public HirWrite Write(HirExpression target, HirExpression value) => new(Span, assigned: null, target, value);

    /// <summary>`let name: type = value`.</summary>
    public HirLet Let(string name, HirType type, HirExpression value) => new(Span, mut: null, new HirBinding(Span, Word(name), type, value));

    /// <summary>`for variable in iterable { body }`.</summary>
    public HirLoop For(string variable, HirExpression iterable, HirBlock body) =>
        new(Span, new HirOver(Span, mut: null, new HirLoopVariable(Span, Word(variable)), index: null, iterable), body);

    /// <summary>
    /// `fn name(parameters) effect row -> returns { body }`, a function without generics, whose row names
    /// <paramref name="effect"/> alone, or none when it is null.
    /// </summary>
    public HirFn Fn(string name, IReadOnlyList<HirValueParameter> parameters, string? effect, HirType returns, HirBlock body)
    {
        HirEffectRow? row = null;
        if (effect is not null)
        {
            row = new HirEffectRow(Span, [new HirEffectName(Span, [new HirEffectSegment(Span, Word(effect))])]);
        }

        var signature = new HirSignature(Span, generics: null, new HirParameterList<HirValueParameter>(Span, Word("("), parameters), where: null, row, returns);
        return new HirFn(Span, test: false, Word(name), rec: null, signature, body);
    }

    public HirValueParameter Parameter(string name, HirType type) => new(Span, Word(name), type);

    /// <summary>`impl Trait&lt;…&gt; { methods }`, whose methods read and write the fields of <paramref name="state"/> by their bare names.</summary>
    public HirImpl Impl(HirNamedType trait, IReadOnlyList<HirFn> methods, HirState? state) => new(Span, generics: null, trait, where: null, methods, state);
}
