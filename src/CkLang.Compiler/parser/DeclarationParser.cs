using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads the items of a stdlib unit: machine leaves, newtypes, aliases, traits, impls, operators and bodyless
/// functions. A program declares none of these yet, so only a stdlib unit is read with them. A form not listed here
/// is a parse error.
/// </summary>
public sealed class DeclarationParser
{
    private readonly TokenCursor _cursor;
    private readonly TypeParser _types;
    private readonly ExpressionParser _expressions;
    private readonly Func<Block> _block;
    private readonly IReadOnlyDictionary<string, Func<Item>> _items;

    public DeclarationParser(TokenCursor cursor, TypeParser types, ExpressionParser expressions, Func<Block> block)
    {
        _cursor = cursor;
        _types = types;
        _expressions = expressions;
        _block = block;
        _items = new Dictionary<string, Func<Item>>(StringComparer.Ordinal)
        {
            [Newtype] = ParseNewtype,
            [TypeWord] = () => new AliasDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.TypeName),
                _cursor.Expect(EqualsSign), _types.ParseType()),
            [Trait] = ParseTrait,
            [Impl] = ParseImpl,
            [Operator] = ParseOperator,
            [Fn] = ParseSignature,
        };
    }

    private SourceText File => _cursor.File;

    public Item Parse() =>
        _cursor.Current.Kind == TokenKind.Identifier && _items.TryGetValue(_cursor.Current.Text, out var parse)
            ? parse()
            : throw _cursor.Unexpected(Expectations.Declaration);

    /// <summary>A machine leaf, `newtype i8 { size: 8, … }`, or `newtype List&lt;T, size: Size&gt; composes …`.</summary>
    private Item ParseNewtype()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        if (_cursor.Current.Is(OpenBrace))
        {
            var (open, attributes, close) = ParseAttributes();
            return new LeafDecl(File, keyword, name, open, attributes, close);
        }

        return new NewtypeDecl(File, keyword, name, ParseGenerics(), ParseComposes());
    }

    private TraitDecl ParseTrait()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        var generics = ParseGenerics();
        var composes = _cursor.Current.Is(Composes) ? ParseComposes() : null;
        var open = _cursor.Expect(OpenBrace);
        var methods = new List<FnSignature>();
        while (_cursor.Current.Is(Fn))
        {
            methods.Add(ParseSignature());
        }

        return new TraitDecl(File, keyword, name, generics, composes, open, methods, _cursor.Expect(CloseBrace));
    }

    private ImplDecl ParseImpl()
    {
        var keyword = _cursor.Take();
        var trait = _types.ParseType();
        var open = _cursor.Expect(OpenBrace);
        var methods = new List<ImplMethod>();
        while (_cursor.Current.Is(Fn))
        {
            methods.Add(new ImplMethod(File, ParseSignature(), _cursor.Expect(EqualsSign), ParseCall()));
        }

        return new ImplDecl(File, keyword, trait, open, methods, _cursor.Expect(CloseBrace));
    }

    /// <summary>
    /// `operator infix + { … } (a: A, b: B) -> R = body`. No operator glyph lexes yet, so the glyph is the punctuation
    /// tokens that follow the fixity with no space between them.
    /// </summary>
    private OperatorDecl ParseOperator()
    {
        var keyword = _cursor.Take();
        var fixity = _cursor.ExpectName(Expectations.Fixity);
        var glyph = new List<Token>();
        while (_cursor.Current.Kind == TokenKind.Punctuation && !_cursor.Current.Is(OpenBrace)
            && (glyph.Count == 0 || _cursor.Current.LeadingTrivia.Length == 0))
        {
            glyph.Add(_cursor.Take());
        }

        if (glyph.Count == 0)
        {
            throw _cursor.Unexpected(Expectations.Glyph);
        }

        var (open, attributes, close) = ParseAttributes();
        return new OperatorDecl(File, keyword, fixity, glyph, open, attributes, close,
            ParseParameters(OpenParen, CloseParen, typed: true), _cursor.Expect(Arrow), _types.ParseType(),
            _cursor.Expect(EqualsSign), _cursor.Current.Is(If) ? ParseConditional() : ParseCall());
    }

    /// <summary>`fn name&lt;T&gt;(a: T) -> R where T is …`, the generics and the `where` clause each when present.</summary>
    private FnSignature ParseSignature() =>
        new(File, _cursor.Take(), _cursor.ExpectName(Expectations.FunctionName), ParseGenerics(),
            ParseParameters(OpenParen, CloseParen, typed: true), _cursor.Expect(Arrow), _types.ParseType(),
            _cursor.Current.Is(Where) ? ParseWhere() : null);

    private ParameterList? ParseGenerics() =>
        _cursor.Current.Is(Less) ? ParseParameters(Less, Greater, typed: false) : null;

    /// <summary>One parameter or more between <paramref name="open"/> and <paramref name="close"/>; a generic one may leave out its type.</summary>
    private ParameterList ParseParameters(string open, string close, bool typed)
    {
        var start = _cursor.Expect(open);
        var parameters = new List<Parameter>();
        Parameter parameter;
        do
        {
            var name = _cursor.ExpectName(Expectations.BindingName);
            var colon = typed ? _cursor.Expect(Colon) : _cursor.TakeIf(Colon);
            parameter = new Parameter(File, name, colon, colon is null ? null : _types.ParseType(), _cursor.TakeIf(Comma));
            parameters.Add(parameter);
        }
        while (parameter.Comma is not null);

        return new ParameterList(File, start, parameters, _cursor.Expect(close));
    }

    private ComposesClause ParseComposes() => new(File, _cursor.ExpectWord(Composes), _types.ParseTypeList());

    private WhereClause ParseWhere()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        var isWord = _cursor.ExpectWord(Is);
        var types = new List<(Token? Or, TypeRef Type)> { (null, _types.ParseType()) };
        while (_cursor.Current.Is(Or))
        {
            types.Add((_cursor.Take(), _types.ParseType()));
        }

        return new WhereClause(File, keyword, name, isWord, types);
    }

    /// <summary>`{ name: value, … }`; the comma after the last attribute is optional.</summary>
    private (Token Open, IReadOnlyList<NamedValue> Attributes, Token Close) ParseAttributes()
    {
        var open = _cursor.Expect(OpenBrace);
        var attributes = new List<NamedValue>();
        while (!_cursor.Current.Is(CloseBrace) && (attributes.Count == 0 || attributes[^1].Comma is not null))
        {
            var name = _cursor.ExpectName(Expectations.FieldName);
            var colon = _cursor.Expect(Colon);
            var integer = _cursor.Current.Kind == TokenKind.Integer ? _cursor.Take() : null;
            attributes.Add(new NamedValue(File, name, colon, integer, integer is null ? _types.ParseType() : null,
                _cursor.TakeIf(Comma)));
        }

        return (open, attributes, _cursor.Expect(CloseBrace));
    }

    /// <summary>`Floor::leaf::&lt;T&gt;(a, b)` or `trait.method(a, b)`.</summary>
    private CallBody ParseCall()
    {
        var receiver = _cursor.ExpectName(Expectations.FunctionName);
        var separator = _cursor.TakeIf(PathSeparator) ?? _cursor.Expect(Dot);
        var method = _cursor.ExpectName(Expectations.FunctionName);
        var turbofish = _cursor.TakeIf(PathSeparator);
        var typeArguments = turbofish is null ? null : _types.ParseArguments();
        var open = _cursor.Expect(OpenParen);
        var arguments = new List<(Token Name, Token? Comma)>();
        do
        {
            arguments.Add((_cursor.ExpectName(Expectations.BindingName), _cursor.TakeIf(Comma)));
        }
        while (arguments[^1].Comma is not null);

        return new CallBody(File, receiver, separator, method, turbofish, typeArguments, open, arguments,
            _cursor.Expect(CloseParen));
    }

    private ConditionalBody ParseConditional() =>
        new(File, _cursor.Take(), _expressions.Parse(), _block(), _cursor.ExpectWord(Else), _block());
}
