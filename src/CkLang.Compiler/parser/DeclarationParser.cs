using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// Reads the items of every file, a program's or a stdlib unit's, through one table: functions, constants, records,
/// data types, effects, machine leaves, newtypes, aliases, traits, impls, mocks, actors and operators. Which of them a program may
/// declare is the checker's ruling, not the parser's.
/// </summary>
public sealed class DeclarationParser
{
    private readonly TokenCursor _cursor;
    private readonly TypeParser _types;
    private readonly PathReader _paths;
    private readonly ExpressionParser _expressions;
    private readonly IReadOnlyDictionary<string, Func<Item>> _items;

    public DeclarationParser(TokenCursor cursor, TypeParser types, PathReader paths, ExpressionParser expressions)
    {
        _cursor = cursor;
        _paths = paths;
        _types = types;
        _expressions = expressions;
        _items = new Dictionary<string, Func<Item>>(StringComparer.Ordinal)
        {
            [Fn] = () => ParseFn(),
            [TestWord] = () => ParseFn(_cursor.Take()),
            [Const] = () => new ConstDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.ConstantName),
                _cursor.Expect(Colon), _types.ParseType(), _cursor.Expect(EqualsSign), _expressions.Parse(),
                _cursor.Expect(Semicolon)),
            [Record] = ParseRecord,
            [Data] = ParseData,
            [EffectWord] = ParseEffect,
            [Newtype] = ParseNewtype,
            [TypeWord] = ParseAlias,
            [Trait] = ParseTrait,
            [Impl] = () => new ImplDecl(File, _cursor.Take(), _types.ParseType(), _types.ParseWhere(), _cursor.Expect(OpenBrace),
                ParseMembers(_types.ParsePart), _cursor.Expect(CloseBrace)),
            [Operator] = ParseOperator,
            [Mock] = ParseMock,
            [ActorWord] = ParseActor,
            [Composes] = RefuseComposes,
        };
    }

    private SourceText File => _cursor.File;

    public Item Parse() =>
        _cursor.Current.Kind == TokenKind.Identifier && _items.TryGetValue(_cursor.Current.Text, out var parse)
            ? parse()
            : throw _cursor.Unexpected(Expectations.Item);

    /// <summary>
    /// `fn rec&lt;N&gt; name&lt;T&gt;(a: T) where T is … effect Row -> R` and its body, when one follows, after
    /// <paramref name="test"/>, the `test` that makes it a test, when it is one.
    /// </summary>
    private FnDecl ParseFn(Token? test = null) => ParseFn(test, ParseBinders, () => null);

    /// <summary>
    /// A function of an actor: its `&lt;…&gt;`, when it writes one, holds what a receive takes, its message's type and
    /// its slots, as `fn receive&lt;Add, 64&gt;(m: Add)`, and no generics.
    /// </summary>
    private FnDecl ParseActorFn() => ParseFn(null, () => null, () => _cursor.Current.Is(Less) ? _types.ParseArguments() : null);

    private FnDecl ParseFn(Token? test, Func<ParameterList?> generics, Func<TypeArguments?> takes) =>
        new(File, test, new FnSignature(File, _cursor.ExpectWord(Fn), ParseRecursion(), ParseAnswered(), _cursor.ExpectName(Expectations.FunctionName),
                _cursor.Current.Is(OpenBrace) ? ParseAttributes() : null, generics(), takes(),
                _types.ParseFunctionParameters(),
                _types.ParseWhere(),
                _cursor.Current.Is(EffectWord) ? new EffectRow(File, _cursor.Take(), _cursor.Separated(ParseRowEntry)) : null,
                _cursor.Expect(Arrow), ParseResult()),
            ParseBody());

    /// <summary>`File::` before a function's name, the effect whose operation it answers, or null when its name follows alone.</summary>
    private AnsweredEffect? ParseAnswered()
    {
        if (_paths.AnsweredEffect() is not { } answered)
        {
            return null;
        }

        return new AnsweredEffect(File, answered.Effect, answered.Separator);
    }

    /// <summary>`rec&lt;N&gt;` after `fn`, or null when no `rec` follows; N is a bound, as a `while&lt;N&gt;`'s is.</summary>
    private RecursionBound? ParseRecursion()
    {
        if (!_cursor.Current.Is(Rec))
        {
            return null;
        }

        var rec = _cursor.Take();
        var open = _cursor.Expect(Less);
        var bound = _expressions.ParseBound();
        return new RecursionBound(File, rec, open, bound, _cursor.Expect(Greater));
    }

    /// <summary>The type after `->`, which ends the signature: a `where` or an effect row after it is refused.</summary>
    private TypeRef ParseResult()
    {
        var result = _types.ParseType();
        return _cursor.Current.Is(Where) || _cursor.Current.Is(EffectWord) ? throw _cursor.Unexpected(Expectations.AfterResult) : result;
    }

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

    /// <summary>
    /// The members of a trait or an impl, in any order, up to its `}`: each method, and each field a name and a colon
    /// start, which <paramref name="field"/> reads: a trait's `bar: Int`, an impl's `bar: 3`.
    /// </summary>
    private List<Node> ParseMembers(Func<Node> field)
    {
        var members = new List<Node>();
        while (!_cursor.Current.Is(CloseBrace))
        {
            if (_cursor.Current.Is(Fn))
            {
                members.Add(ParseFn());
            }
            else if (TokenCursor.IsName(_cursor.Current) && _cursor.Peek(1).Is(Colon))
            {
                members.Add(field());
            }
            else
            {
                throw _cursor.Unexpected(Expectations.TraitMember);
            }
        }

        return members;
    }

    /// <summary>
    /// `{ field: Type, … }`, the fields of a record or of a variant, one or more, or null for one of no field, written
    /// without braces.
    /// </summary>
    private ParameterList? ParseOptionalFields() =>
        _cursor.Current.Is(OpenBrace) ? _types.ParseParameters(OpenBrace, CloseBrace, Expectations.FieldName, typed: true) : null;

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
        new(File, _cursor.Expect(Bar), _cursor.ExpectName(Expectations.VariantName), ParseBinders(), ParseOptionalFields());

    /// <summary>`mock { let mut lines: … = …; fn line(…) … }`: the fields of its state and its functions, in any order.</summary>
    private MockBlock ParseMock()
    {
        var keyword = _cursor.Take();
        var open = _cursor.Expect(OpenBrace);
        var members = new List<Node>();
        while (!_cursor.Current.Is(CloseBrace))
        {
            members.Add(ParseMockMember());
        }

        return new MockBlock(File, keyword, open, members, _cursor.Take());
    }

    /// <summary>A field of a mock's state, `let mut lines: … = …;`, or one of its functions.</summary>
    private Node ParseMockMember()
    {
        if (_cursor.Current.Is(Let))
        {
            return _expressions.ParseLet(typed: true);
        }

        if (_cursor.Current.Is(Fn))
        {
            return ParseFn();
        }

        throw _cursor.Unexpected(Expectations.MockMember);
    }

    /// <summary>`actor Tally { let mut count: Int = 0; fn receive&lt;Add, 64&gt;(m: Add) -> Int { … } }`: its fields and its functions, in any order.</summary>
    private ActorDecl ParseActor()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        var open = _cursor.Expect(OpenBrace);
        var members = new List<Node>();
        while (!_cursor.Current.Is(CloseBrace))
        {
            members.Add(ParseActorMember());
        }

        return new ActorDecl(File, keyword, name, open, members, _cursor.Take());
    }

    /// <summary>A field of an actor, `let mut count: Int = 0;`, or one of its functions.</summary>
    private Node ParseActorMember()
    {
        if (_cursor.Current.Is(Let))
        {
            return _expressions.ParseLet(typed: true);
        }

        if (_cursor.Current.Is(Fn))
        {
            return ParseActorFn();
        }

        throw _cursor.Unexpected(Expectations.ActorMember);
    }

    private EffectDecl ParseEffect() =>
        new(File, _cursor.Take(), _cursor.ExpectName(Expectations.EffectName), _cursor.Expect(OpenBrace), ParseMethods(),
            _cursor.Expect(CloseBrace));

    /// <summary>
    /// `Clock` or `console::Terminal`: a name or a path of names, nothing else, so `effect List&lt;i8&gt;`,
    /// `effect Foo&lt;i8&gt;::Bar` and `effect Log { a: 1 }` are refused.
    /// </summary>
    private RowEntry ParseRowEntry() => new(File, _expressions.ParseEffectName(), _cursor.TakeIf(Comma));

    /// <summary>`type Size = Int`: another name for a type, which derives nothing, since it is the type it names.</summary>
    private AliasDecl ParseAlias()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        var generics = ParseGenerics();
        var equalsSign = _cursor.Expect(EqualsSign);
        var alias = new AliasDecl(File, keyword, name, generics, equalsSign, _types.ParseType());
        RefuseDerive(name, "an alias, the type it names");
        return alias;
    }

    /// <summary>
    /// A machine leaf, `newtype i8 { size: 8, … }`, a distinct type over a representation, `newtype Meters = Int` or
    /// `newtype Decimal&lt;places: Size&gt; = i64`, with the traits it derives, or a type the layout layer stores,
    /// `newtype List&lt;T, size: Size&gt;`. Only a distinct type has a representation to derive from. A distinct type
    /// of the kernel writes its attributes after its name, as a machine leaf does: `newtype KernelPath { terminated:
    /// true } = String&lt;size: 64&gt;`.
    /// </summary>
    private Item ParseNewtype()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        AttributeBlock? attributes = null;
        if (_cursor.Current.Is(OpenBrace))
        {
            attributes = ParseAttributes();
            if (!_cursor.Current.Is(EqualsSign))
            {
                var leaf = new LeafDecl(File, keyword, name, attributes);
                RefuseDerive(name, "a machine leaf");
                return leaf;
            }
        }

        var generics = ParseGenerics();
        if (_cursor.TakeIf(EqualsSign) is not { } equalsSign)
        {
            RefuseDerive(name, "a newtype the layout layer stores, with no representation");
            return new NewtypeDecl(File, keyword, name, generics);
        }

        var representation = _types.ParseType();
        return new DistinctDecl(File, keyword, name, attributes, generics, equalsSign, representation, ParseDerive());
    }

    /// <summary>`derive(*)` or `derive(Add, Sub)` after a representation, or null when neither follows.</summary>
    private DeriveClause? ParseDerive()
    {
        if (_cursor.Current.Kind == TokenKind.DeriveAll)
        {
            return new DeriveEvery(File, _cursor.Take());
        }

        if (!_cursor.Current.Is(Derive))
        {
            return null;
        }

        var keyword = _cursor.Take();
        var open = _cursor.Expect(OpenParen);
        var traits = _cursor.Separated(ParseDerived);
        var close = _cursor.Expect(CloseParen);
        return new DeriveTraits(File, keyword, open, traits, close);
    }

    /// <summary>
    /// A trait of a `derive(…)` list, by its name. A `*` in the list is refused: every trait is `derive(*)`, one token,
    /// and a `*` alone is a multiplication.
    /// </summary>
    private DerivedTrait ParseDerived()
    {
        if (_cursor.Current.Is(Times))
        {
            throw _cursor.Refuse(_cursor.Current.Span, $"`{Times}` in a `{Derive}` list derives nothing: every trait is `{DeriveAll}`, written whole",
                $"Write `{DeriveAll}` alone, with no space and no other trait, or name each trait, as `{Derive}(Add, Ord)`.", ErrorCodes.DeriveStar);
        }

        var name = _cursor.ExpectName(Expectations.TraitName);
        return new DerivedTrait(File, name, _cursor.TakeIf(Comma));
    }

    /// <summary>
    /// Refuses a `derive` after <paramref name="name"/>, which is <paramref name="what"/>: only a newtype over a
    /// representation has one to inherit from.
    /// </summary>
    private void RefuseDerive(Token name, string what)
    {
        if (!_cursor.Current.Is(Derive) && _cursor.Current.Kind != TokenKind.DeriveAll)
        {
            return;
        }

        throw _cursor.Refuse(_cursor.Current.Span, $"`{name.Text}` is {what}, so it derives nothing: only a newtype over a representation derives",
            $"Derive after the representation of a newtype, as in `newtype Meters = Int {Derive}(Add)`.", ErrorCodes.DeriveWithoutRepresentation);
    }

    /// <summary>
    /// `composes` where an item starts, as after `newtype Meters = Int`: a type gets a trait through an `impl` with its
    /// bodies, and a newtype also through `derive`, which inherits its representation's. Only a trait's head reads
    /// `composes`.
    /// </summary>
    private Item RefuseComposes() =>
        throw _cursor.Refuse(_cursor.Current.Span, "a type gets a trait through an `impl`, and a newtype also through `derive`; never through `composes`",
            "Write one `impl` per trait, as in `impl Show<Meters> { fn show(x: Meters) -> String = … }`, or derive a trait of a newtype's representation, as in `newtype Meters = Int derive(Show)`.",
            ErrorCodes.ComposesOnAType);

    /// <summary>
    /// `record Person { name: String }`, or `record EndOfInput`, a record of no field, whose one value is its name, so
    /// it takes no type parameters: a type argument would be a second value its name cannot tell apart.
    /// </summary>
    private RecordDecl ParseRecord()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.RecordName);
        var generics = ParseGenerics();
        var fields = ParseOptionalFields();
        if (generics is not null && fields is null)
        {
            throw _cursor.Refuse(generics.Open.Span, $"`{name.Text}` holds no field, so it takes no type parameters",
                $"Declare it as `record {name.Text}`, or write the fields its type parameters type.", ErrorCodes.FieldlessRecordGeneric);
        }

        return new RecordDecl(File, keyword, name, generics, fields);
    }

    private TraitDecl ParseTrait()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.TypeName);
        var generics = ParseGenerics();
        var composes = _cursor.Current.Is(Composes) ? ParseComposes() : null;
        var where = _types.ParseWhere();
        return new TraitDecl(File, keyword, name, generics, composes, where, _cursor.Expect(OpenBrace),
            ParseMembers(() => _types.ParseParameter(Expectations.FieldName, typed: true)), _cursor.Expect(CloseBrace));
    }

    /// <summary>
    /// `operator infix + { … } (a: A, b: B) -> R = body`. No operator glyph lexes yet, so the glyph is the punctuation
    /// tokens that follow the fixity with no space between them.
    /// </summary>
    private OperatorDecl ParseOperator()
    {
        var keyword = _cursor.Take();
        var fixity = _cursor.Current.Is(Infix) || _cursor.Current.Is(Prefix)
            ? _cursor.Take()
            : throw _cursor.Unexpected(Expectations.Fixity);
        return new OperatorDecl(File, keyword, fixity, ParseGlyph(), ParseAttributes(),
            _types.ParseParameters(OpenParen, CloseParen, Expectations.BindingName, typed: true, empty: true),
            _cursor.Expect(Arrow), _types.ParseType(), ParseBody() ?? throw _cursor.Unexpected(Expectations.Body));
    }

    /// <summary>
    /// The glyph an operator declares: one word, as `rem`, or adjacent punctuation, read before any operator glyph
    /// exists, so `&lt;=` arrives as `&lt;` and `=`.
    /// </summary>
    private List<Token> ParseGlyph()
    {
        if (TokenCursor.IsName(_cursor.Current))
        {
            return [_cursor.Take()];
        }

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

        return glyph;
    }

    /// <summary>The generic parameters of a type or a trait, each value parameter of which may give its default.</summary>
    private ParameterList? ParseGenerics() => _cursor.Current.Is(Less) ? _types.ParseGenerics(defaults: true) : null;

    /// <summary>The generic parameters of a function or an impl, which no type is written with, or of a variant, which lists its data type's: none gives a default.</summary>
    private ParameterList? ParseBinders() => _cursor.Current.Is(Less) ? _types.ParseGenerics(defaults: false) : null;

    private ComposesClause ParseComposes() => new(File, _cursor.ExpectWord(Composes), _types.ParseTypeList());

    /// <summary>`{ name: value, … }`, after a leaf's name, an operator's glyph or a function's name; the comma after the last attribute is optional.</summary>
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
