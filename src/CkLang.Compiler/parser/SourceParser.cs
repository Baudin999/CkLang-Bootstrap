using CkLang.Compiler.Foundation;
using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;
using static CkLang.Compiler.Lexer.Syntax;

namespace CkLang.Compiler.Parser;

/// <summary>
/// The recursive-descent parser of every file, and the reader of blocks and their statements. It consumes every
/// token, trivia included, so the tree it builds prints back as the exact file it came from. It stops at the first
/// error.
/// </summary>
public sealed class SourceParser
{
    private readonly TokenCursor _cursor;
    private readonly TypeParser _types;
    private readonly ExpressionParser _expressions;
    private readonly DeclarationParser _declarations;

    private SourceParser(TokenCursor cursor, OperatorTable operators)
    {
        _cursor = cursor;
        _types = new TypeParser(cursor);
        _expressions = new ExpressionParser(cursor, _types, operators, ParseBlock);
        _declarations = new DeclarationParser(cursor, _types, _expressions, ParseBlock);
    }

    private SourceText File => _cursor.File;

    /// <summary>A program file or a stdlib unit: the same grammar reads both.</summary>
    public static SourceFile Parse(SourceText file, LexerRules rules, OperatorTable operators) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules)), operators).ParseFile();

    private SourceFile ParseFile()
    {
        var module = new ModuleDecl(File, _cursor.ExpectWord(Mod), _cursor.ExpectName(Expectations.ModuleName));
        var items = new List<Item>();
        while (_cursor.Current.Kind != TokenKind.EndOfFile)
        {
            items.Add(_declarations.Parse());
        }

        return new SourceFile(File, module, items, _cursor.Current);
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
            throw new DiagnosticException(File, keyword.Span,
                "a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor",
                "Write the most iterations this loop may take, as in `while<16> n < 10 { ... }`.",
                code: ErrorCodes.UnboundedWhile);
        }

        var open = _cursor.Take();
        var bound = _cursor.Current.Kind == TokenKind.Integer
            ? _cursor.Take()
            : throw _cursor.Unexpected(Expectations.IntegerBound);
        return new WhileStatement(File, keyword, open, bound, _cursor.Expect(Greater), _expressions.Parse(),
            ParseBlock());
    }
}
