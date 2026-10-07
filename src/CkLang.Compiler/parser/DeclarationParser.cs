using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads the items of every file, a program's or a stdlib unit's, through one table: functions, constants, records,
/// data types, effects, machine leaves, newtypes, aliases, traits, impls and operators. Which of them a program may
/// declare is the checker's ruling, not the parser's.
/// </summary>
public sealed class DeclarationParser
{
    private readonly TokenCursor _cursor;
    private readonly TypeParser _types;
    private readonly ExpressionParser _expressions;
    private readonly IReadOnlyDictionary<string, Func<Item>> _items;

    public DeclarationParser(TokenCursor cursor, TypeParser types, ExpressionParser expressions)
    {
        _cursor = cursor;
        _types = types;
        _expressions = expressions;
        _items = new Dictionary<string, Func<Item>>(StringComparer.Ordinal)
        {
            [Fn] = ParseFn,
            [Const] = () => new ConstDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.ConstantName),
                _cursor.Expect(Colon), _types.ParseType(), _cursor.Expect(EqualsSign), _expressions.Parse(),
                _cursor.Expect(Semicolon)),
            [Record] = () => new RecordDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.RecordName), null,
                ParseFields()),
            [Data] = ParseData,
            [EffectWord] = ParseEffect,
            [Newtype] = ParseNewtype,
            [TypeWord] = () => new AliasDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.TypeName),
                _cursor.Expect(EqualsSign), _types.ParseType()),
            [Trait] = ParseTrait,
            [Impl] = () => new ImplDecl(File, _cursor.Take(), ParseGenerics(), _types.ParseType(), _cursor.Expect(OpenBrace), ParseMethods(),
                _cursor.Expect(CloseBrace)),
            [Operator] = ParseOperator,
        };
    }

    private SourceText File => _cursor.File;

    public Item Parse() =>
        _cursor.Current.Kind == TokenKind.Identifier && _items.TryGetValue(_cursor.Current.Text, out var parse)
            ? parse()
            : throw _cursor.Unexpected(Expectations.Item);

    /// <summary>`fn name&lt;T&gt;(a: T) -> R where T is …` and its body, when one follows.</summary>
    private FnDecl ParseFn() =>
        new(File, new FnSignature(File, _cursor.Take(), _cursor.ExpectName(Expectations.FunctionName), ParseGenerics(),
                ParseParameters(OpenParen, CloseParen, Expectations.BindingName, typed: true, empty: true),
                _cursor.Expect(Arrow), _types.ParseType(),
                _cursor.Current.Is(EffectWord) ? new EffectRow(File, _cursor.Take(), _cursor.Separated(ParseRowEntry)) : null,
                _cursor.Current.Is(Where) ? ParseWhere() : null),
            ParseBody());

    /// <summary>`= expression` or a block; null when neither follows, as after a Floor leaf or a trait's method.</summary>
    private FnBody? ParseBody()
    {
        if (_cursor.TakeIf(EqualsSign) is { } equalsSign)
        {
            return new FnBody(File, null, equalsSign, _expressions.Parse());
        }

        return _cursor.Current.Is(OpenBrace) ? new FnBody(File, _expressions.ParseBlock(), null, null) : null;
    }

    private List<FnDecl> ParseMethods()
    {
        var methods = new List<FnDecl>();
        while (_cursor.Current.Is(Fn))
        {
            methods.Add(ParseFn());
        }

        return methods;
    }

    /// <summary>`{ field: Type, … }`, the fields of a record or of a variant, one or more.</summary>
    private ParameterList ParseFields() => ParseParameters(OpenBrace, CloseBrace, Expectations.FieldName, typed: true);

    /// <summary>`data Name&lt;T&gt; { | Variant&lt;T&gt; { field: T, … } | Variant }`, one variant or more.</summary>
    private DataDecl ParseData()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.DataName);
        var generics = ParseGenerics();
        var open = _cursor.Expect(OpenBrace);
        var variants = new List<RecordDecl> { ParseVariant() };
        while (_cursor.Current.Is(Bar))
        {
            variants.Add(ParseVariant());
        }

        return new DataDecl(File, keyword, name, generics, open, variants, _cursor.Expect(CloseBrace));
    }

    /// <summary>`| Name&lt;T&gt; { field: T, … }`, a record opened by its `|`, `| Name`, an empty one, or `| Name&lt;T&gt;`.</summary>
    private RecordDecl ParseVariant() =>
        new(File, _cursor.Expect(Bar), _cursor.ExpectName(Expectations.VariantName), ParseGenerics(),
            _cursor.Current.Is(OpenBrace) ? ParseFields() : null);

    private EffectDecl ParseEffect() =>
        new(File, _cursor.Take(), _cursor.ExpectName(Expectations.EffectName), _cursor.Expect(OpenBrace), ParseMethods(),
            _cursor.Expect(CloseBrace));

    /// <summary>`Clock` or `console::Terminal`: a name or a path, nothing else, so `effect List&lt;i8&gt;` is refused.</summary>
    private RowEntry ParseRowEntry() => new(File, _expressions.ParseNamed(), _cursor.TakeIf(Comma));

    /// <summary>A machine leaf, `newtype i8 { size: 8, … }`, or `newtype List&lt;T, size: Size&gt; composes …`.</summary>
    private Item ParseNewtype()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        return _cursor.Current.Is(OpenBrace)
            ? new LeafDecl(File, keyword, name, ParseAttributes())
            : new NewtypeDecl(File, keyword, name, ParseGenerics(), ParseComposes());
    }

    private TraitDecl ParseTrait()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        var generics = ParseGenerics();
        var composes = _cursor.Current.Is(Composes) ? ParseComposes() : null;
        return new TraitDecl(File, keyword, name, generics, composes, _cursor.Expect(OpenBrace), ParseMethods(),
            _cursor.Expect(CloseBrace));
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

        return new OperatorDecl(File, keyword, fixity, glyph, ParseAttributes(),
            ParseParameters(OpenParen, CloseParen, Expectations.BindingName, typed: true, empty: true),
            _cursor.Expect(Arrow), _types.ParseType(), ParseBody() ?? throw _cursor.Unexpected(Expectations.Body));
    }

    private ParameterList? ParseGenerics() =>
        _cursor.Current.Is(Less) ? ParseParameters(Less, Greater, Expectations.BindingName, typed: false) : null;

    /// <summary>
    /// Parameters between <paramref name="open"/> and <paramref name="close"/>, one or more unless
    /// <paramref name="empty"/>; a generic one, not <paramref name="typed"/>, may leave out its type.
    /// </summary>
    private ParameterList ParseParameters(string open, string close, string what, bool typed, bool empty = false) =>
        new(File, _cursor.Expect(open), _cursor.Separated(() => ParseParameter(what, typed), empty ? close : null),
            _cursor.Expect(close));

    private Parameter ParseParameter(string what, bool typed)
    {
        var name = _cursor.ExpectName(what);
        var colon = typed ? _cursor.Expect(Colon) : _cursor.TakeIf(Colon);
        return new Parameter(File, name, colon, colon is null ? null : _types.ParseType(), _cursor.TakeIf(Comma));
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
    private AttributeBlock ParseAttributes() =>
        new(File, _cursor.Expect(OpenBrace), _cursor.Separated(ParseAttribute, CloseBrace, trailing: true),
            _cursor.Expect(CloseBrace));

    /// <summary>`name: expression`, or `trait: Type`, the one attribute whose value is a type.</summary>
    private NamedValue ParseAttribute()
    {
        var name = _cursor.ExpectAnyWord(Expectations.FieldName);
        var colon = _cursor.Expect(Colon);
        return name.Is(Trait)
            ? new NamedValue(File, name, colon, null, _types.ParseType(), _cursor.TakeIf(Comma))
            : new NamedValue(File, name, colon, _expressions.Parse(), null, _cursor.TakeIf(Comma));
    }
}
