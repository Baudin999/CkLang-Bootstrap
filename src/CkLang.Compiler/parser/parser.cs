using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The recursive-descent parser. It consumes every token, trivia included, so the tree it builds prints back as the
/// exact file it came from. It stops at the first error.
/// </summary>
public sealed class SourceParser
{
    private readonly TokenCursor _cursor;
    private readonly TypeParser _types;
    private readonly ExpressionParser _expressions;
    private readonly Func<Item> _item;

    private SourceParser(TokenCursor cursor, OperatorTable operators, bool unit)
    {
        _cursor = cursor;
        _types = new TypeParser(cursor);
        _expressions = new ExpressionParser(cursor, _types, operators);
        _item = unit ? new DeclarationParser(cursor, _types, _expressions, ParseBlock).Parse : ParseItem;
    }

    private SourceText File => _cursor.File;

    /// <summary>A program file: its items are `fn`, `const` and `record`.</summary>
    public static SourceFile Parse(SourceText file, LexerRules rules, OperatorTable operators) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules)), operators, unit: false).ParseFile();

    /// <summary>A stdlib unit: its items are the declarations <see cref="DeclarationParser"/> reads.</summary>
    public static SourceFile ParseUnit(SourceText file, LexerRules rules, OperatorTable operators) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules)), operators, unit: true).ParseFile();

    private SourceFile ParseFile()
    {
        var module = new ModuleDecl(File, _cursor.ExpectWord(Mod), _cursor.ExpectName(Expectations.ModuleName));
        var items = new List<Item>();
        while (_cursor.Current.Kind != TokenKind.EndOfFile)
        {
            items.Add(_item());
        }

        return new SourceFile(File, module, items, _cursor.Current);
    }

    private Item ParseItem()
    {
        if (_cursor.Current.Is(Fn))
        {
            return new FnDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.FunctionName),
                _cursor.Expect(OpenParen), _cursor.Expect(CloseParen), _cursor.Expect(Arrow), _types.ParseType(),
                ParseFnBody());
        }

        if (_cursor.Current.Is(Const))
        {
            return new ConstDecl(File, _cursor.Take(), _cursor.ExpectName(Expectations.ConstantName),
                _cursor.Expect(Colon), _types.ParseType(), _cursor.Expect(EqualsSign), _expressions.Parse(),
                _cursor.Expect(Semicolon));
        }

        return _cursor.Current.Is(Record) ? ParseRecord() : throw _cursor.Unexpected(Expectations.Item);
    }

    private FnBody ParseFnBody() =>
        _cursor.TakeIf(EqualsSign) is { } equalsSign
            ? new FnBody(File, null, equalsSign, _expressions.Parse())
            : new FnBody(File, ParseBlock(), null, null);

    private RecordDecl ParseRecord()
    {
        var keyword = _cursor.Take();
        var name = _cursor.ExpectName(Expectations.RecordName);
        var open = _cursor.Expect(OpenBrace);
        var fields = new List<FieldDecl>();
        FieldDecl field;
        do
        {
            field = new FieldDecl(File, _cursor.ExpectName(Expectations.FieldName), _cursor.Expect(Colon),
                _types.ParseType(), _cursor.TakeIf(Comma));
            fields.Add(field);
        }
        while (field.Comma is not null);

        return new RecordDecl(File, keyword, name, open, fields, _cursor.Expect(CloseBrace));
    }

    private Block ParseBlock()
    {
        var open = _cursor.Expect(OpenBrace);
        var statements = new List<Statement>();
        Expression? tail = null;
        while (!_cursor.Current.Is(CloseBrace) && tail is null)
        {
            if (_cursor.Current.Is(Let))
            {
                statements.Add(ParseLet());
            }
            else if (_cursor.Current.Is(While))
            {
                statements.Add(ParseWhile());
            }
            else
            {
                var expression = _expressions.Parse();
                if (_cursor.Current.Is(With))
                {
                    statements.Add(new WithMutStatement(File, expression, _cursor.Take(), _cursor.ExpectWord(Mut),
                        _expressions.Parse(), _cursor.Expect(Semicolon)));
                }
                else
                {
                    tail = expression;
                }
            }
        }

        return new Block(File, open, statements, tail, _cursor.Expect(CloseBrace));
    }

    private LetStatement ParseLet()
    {
        var let = _cursor.Take();
        var mut = _cursor.Current.Is(Mut) ? _cursor.Take() : null;
        return new LetStatement(File, let, mut, _cursor.ExpectName(Expectations.BindingName), _cursor.Expect(Colon),
            _types.ParseType(), _cursor.Expect(EqualsSign), _expressions.Parse(), _cursor.Expect(Semicolon));
    }

    private WhileStatement ParseWhile()
    {
        var keyword = _cursor.Take();
        if (!_cursor.Current.Is(Less))
        {
            throw new DiagnosticException(File, keyword.Span, ErrorCodes.UnboundedWhile,
                "a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor",
                "Write the most iterations this loop may take, as in `while<16> n < 10 { ... }`.");
        }

        var open = _cursor.Take();
        var bound = _cursor.Current.Kind == TokenKind.Integer
            ? _cursor.Take()
            : throw _cursor.Unexpected(Expectations.IntegerBound);
        return new WhileStatement(File, keyword, open, bound, _cursor.Expect(Greater), _expressions.Parse(),
            ParseBlock());
    }
}
