using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir;

/// <summary>
/// Makes the nodes of code no source writes as it stands, the code an `actor` and the config file desugar
/// into, each with the one synthetic span <see cref="Span"/>, inside what it is made from, and each token with its
/// text alone.
/// </summary>
public sealed class Synthesis(SourceText file, TextSpan span)
{
    private const string True = "true";
    private const string False = "false";
    private const string Open = "{";
    private const string OpenParen = "(";
    private const string Minus = "-";
    private const string EqualSign = "==";
    private const string MutWord = "mut";

    /// <summary>The span of every node it makes.</summary>
    public HirSpan Span { get; } = Spans.Synthetic(file, span);

    /// <summary>
    /// The state <paramref name="name"/>, an actor's or a mock's, of <paramref name="fields"/>, and the record it is one
    /// object of, which <paramref name="head"/> names and which declares each field of the state, in its order.
    /// </summary>
    public HirState State(HirSpan head, Token name, IReadOnlyList<HirStateField> fields)
    {
        var typed = new HirTypeHead<HirTypeParameter>(head, name, generics: null);
        var declared = new HirParameterList<HirFieldDecl>(Span, Word(Open), [.. fields.Select(field => field.Field)]);
        var record = new HirRecordDecl(Span, typed, declared, state: true);
        return new HirState(Span, name, fields, record);
    }

    /// <summary>A name or a word, as the source would write it here.</summary>
    public Token Word(string text) => new(TokenKind.Identifier, string.Empty, span.Start, text, span);

    public HirName Name(string text) => new(Span, Word(text));

    public HirBool Bool(bool value) => new(Span, Word(value ? True : False));

    public HirInteger Integer(Token literal) => Integer(literal.Text);

    /// <summary>The integer literal <paramref name="digits"/>, or its negation when <paramref name="negative"/>, as `-1`.</summary>
    public HirInteger Integer(string digits, bool negative = false)
    {
        var sign = negative ? new Token(TokenKind.Punctuation, string.Empty, span.Start, Minus, span) : null;
        return new(Span, sign, new Token(TokenKind.Integer, string.Empty, span.Start, digits, span));
    }

    /// <summary>`first == second`, which the operator's trait answers, as a written one is.</summary>
    public HirApply Equal(HirExpression first, HirExpression second) => Apply(EqualSign, first, second);

    /// <summary>`first op second` for the infix operator <paramref name="op"/>, which its trait answers, as a written one is.</summary>
    public HirApply Apply(string op, HirExpression first, HirExpression second) =>
        new(Span, new Token(TokenKind.Punctuation, string.Empty, span.Start, op, span), first, second);

    /// <summary>`target.name`.</summary>
    public HirField Field(HirExpression target, string name) => new(Span, target, Word(name));

    /// <summary>`target[index]`, a slot of a list.</summary>
    public HirIndex Index(HirExpression target, HirExpression index) => new(Span, target, index);

    /// <summary>`record name { fields }`, a record of no type parameters.</summary>
    public HirRecordDecl Record(string name, IReadOnlyList<HirFieldDecl> fields) =>
        new(Span, new HirTypeHead<HirTypeParameter>(Span, Word(name), generics: null), new HirParameterList<HirFieldDecl>(Span, Word(Open), fields));

    /// <summary>`name: type`, a field of a record or a variant.</summary>
    public HirFieldDecl FieldDecl(string name, HirType type) => new(Span, Word(name), type);

    /// <summary>`data name { variants }`, a data type of no type parameters.</summary>
    public HirData Data(string name, IReadOnlyList<HirVariant> variants) =>
        new(Span, new HirTypeHead<HirTypeParameter>(Span, Word(name), generics: null), variants);

    /// <summary>`| name { fields }`, a variant of a data type, or `| name` when <paramref name="fields"/> is null.</summary>
    public HirVariant DataVariant(string name, IReadOnlyList<HirFieldDecl>? fields = null)
    {
        HirParameterList<HirFieldDecl>? declared = null;
        if (fields is not null)
        {
            declared = new HirParameterList<HirFieldDecl>(Span, Word(Open), fields);
        }

        return new(Span, new HirTypeHead<HirVariantParameter>(Span, Word(name), generics: null), declared);
    }

    /// <summary>`match subject { arms }`.</summary>
    public HirMatch Match(HirExpression subject, IReadOnlyList<HirMatchArm> arms) => new(Span, mut: null, subject, arms);

    /// <summary>`mut match slot { arms }`, whose `Some(binding)` arm writes the filled slot where it lies.</summary>
    public HirMatch MutMatch(HirIndex slot, IReadOnlyList<HirMatchArm> arms) => new(Span, Word(MutWord), slot, arms);

    /// <summary>`| Variant(binding) =&gt; body`, or `| Variant =&gt; body` when <paramref name="binding"/> is null.</summary>
    public HirMatchArm Arm(string variant, string? binding, HirBlock body)
    {
        HirPatternList? values = null;
        if (binding is not null)
        {
            var bound = new HirBindingPattern(Span, Word(binding), type: null);
            values = new HirPatternList(Span, Word(OpenParen), [new HirPatternField(Span, name: null, alone: false, bound)]);
        }

        return new(Span, new HirVariantPattern(Span, [Segment(variant)], values), where: null, body);
    }

    /// <summary>`| binding: Type =&gt; body`, an arm of a union's side of <paramref name="type"/>, its value bound to <paramref name="binding"/>.</summary>
    public HirMatchArm Side(string binding, string type, HirBlock body) =>
        new(Span, new HirBindingPattern(Span, Word(binding), Type(type)), where: null, body);

    /// <summary>`| Case =&gt; body`, an arm that names a case bare, as a union's side of a type of no field.</summary>
    public HirMatchArm Case(string name, HirBlock body) => new(Span, new HirCasePattern(Span, Word(name), []), where: null, body);

    /// <summary>`| Owner::Variant =&gt; body`, an arm that names a variant of no value by its data type's path.</summary>
    public HirMatchArm VariantArm(string owner, string variant, HirBlock body) =>
        new(Span, new HirVariantPattern(Span, [Segment(owner), Segment(variant)], values: null), where: null, body);

    /// <summary>`Owner::Variant`, the value of a variant of no value, named by its data type's path.</summary>
    public HirPath Variant(string owner, string variant) => new(Span, [Segment(owner), Segment(variant)]);

    /// <summary>`name(arguments)`, a call through a bare name, as `Some(answer)` builds its variant.</summary>
    public HirCall Call(string name, IReadOnlyList<HirExpression> arguments) => new(Span, Name(name), arguments);

    /// <summary>`Name&lt;arguments&gt;`, or `Name` alone without them.</summary>
    public HirNamedType Type(string name, IReadOnlyList<HirTypeArgument>? arguments = null) => new(Span, Word(name), arguments);

    public HirSize Size(Token literal) => Size(literal.Text);

    public HirSize Size(string digits) => new(Span, new Token(TokenKind.Integer, string.Empty, span.Start, digits, span));

    /// <summary>`part: value`, a type argument named by the part of its type it gives.</summary>
    public HirPart Part(string part, HirTypeArgument value) => new(Span, trait: null, Word(part), value);

    /// <summary>`List&lt;element, size: slots&gt;`, a list of <paramref name="slots"/> slots of <paramref name="element"/>.</summary>
    public HirNamedType List(HirType element, HirSize slots) => Type(ListType.ListName, [element, Part(ListType.SizePart, slots)]);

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

    public HirCallStatement Statement(HirCall call) => new(Span, call);

    /// <summary>`mut target with value`.</summary>
    public HirWrite Write(HirExpression target, HirExpression value) => new(Span, assigned: null, target, value);

    /// <summary>`let name: type = value`.</summary>
    public HirLet Let(string name, HirType type, HirExpression value) => new(Span, mut: null, new HirBinding(Span, Word(name), type, value));

    /// <summary>`let mut name: type = value`.</summary>
    public HirLet MutLet(string name, HirType type, HirExpression value) => new(Span, Word(MutWord), new HirBinding(Span, Word(name), type, value));

    /// <summary>`for variable in iterable { body }`.</summary>
    public HirLoop For(string variable, HirExpression iterable, HirBlock body) =>
        new(Span, new HirOver(Span, mut: null, new HirLoopVariable(Span, Word(variable)), index: null, iterable), body);

    /// <summary>`for (variable, index) in iterable { body }`.</summary>
    public HirLoop For(string variable, string index, HirExpression iterable, HirBlock body) =>
        new(Span, new HirOver(Span, mut: null, new HirLoopVariable(Span, Word(variable)), new HirLoopVariable(Span, Word(index)), iterable), body);

    /// <summary>`while&lt;bound&gt; condition { body }`.</summary>
    public HirLoop While(HirExpression bound, HirExpression condition, HirBlock body) => new(Span, new HirWhile(Span, bound, condition), body);

    /// <summary>`mut for (variable, index) in iterable { body }`, whose element the body writes where it lies.</summary>
    public HirLoop MutFor(string variable, string index, HirExpression iterable, HirBlock body) =>
        new(Span, new HirOver(Span, Word(MutWord), new HirLoopVariable(Span, Word(variable)), new HirLoopVariable(Span, Word(index)), iterable), body);

    /// <summary>
    /// `fn name(parameters) effect row -> returns { body }`, a function without generics, whose row names
    /// <paramref name="effect"/> alone, or none when it is null.
    /// </summary>
    public HirFn Fn(string name, IReadOnlyList<HirValueParameter> parameters, string? effect, HirType returns, HirBlock body)
    {
        IReadOnlyList<string> effects = [];
        if (effect is not null)
        {
            effects = [effect];
        }

        return Fn(name, parameters, effects, returns, body);
    }

    /// <summary>`fn name(parameters) effect row -> returns { body }`, a function without generics, whose row names <paramref name="effects"/>, none when it is empty.</summary>
    public HirFn Fn(string name, IReadOnlyList<HirValueParameter> parameters, IReadOnlyList<string> effects, HirType returns, HirBlock body)
    {
        HirEffectRow? row = null;
        if (effects.Count > 0)
        {
            row = new HirEffectRow(Span, [.. effects.Select(effect => new HirEffectName(Span, [new HirEffectSegment(Span, Word(effect))]))]);
        }

        var signature = new HirSignature(Span, generics: null, new HirParameterList<HirValueParameter>(Span, Word("("), parameters), where: null, row, returns);
        return new HirFn(Span, test: false, Word(name), rec: null, signature, body);
    }

    public HirValueParameter Parameter(string name, HirType type) => new(Span, null, Word(name), type);

    /// <summary>`impl Trait&lt;…&gt; { methods }`, whose methods read and write the fields of <paramref name="state"/> by their bare names.</summary>
    public HirImpl Impl(HirNamedType trait, IReadOnlyList<HirFn> methods, HirState? state) => new(Span, trait, where: null, fields: [], methods, state);
}
