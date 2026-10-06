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
        _expressions = new ExpressionParser(cursor, _types, operators, ParseBlock, ParseFor);
        _declarations = new DeclarationParser(cursor, _types, _expressions, ParseBlock);
    }

    private SourceText File => _cursor.File;

    /// <summary>A program file or a stdlib unit: the same grammar reads both.</summary>
    public static SourceFile Parse(SourceText file, LexerRules rules, OperatorTable operators) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules)), operators).ParseFile();

    /// <summary>A config file, `config { File &lt;- FileSystem }`, which has no module header.</summary>
    public static ConfigFile ParseConfig(SourceText file, LexerRules rules, OperatorTable operators) =>
        new SourceParser(new TokenCursor(file, CoreLexer.Lex(file, rules)), operators).ParseConfigFile();

    private SourceFile ParseFile()
    {
        var mod = _cursor.ExpectWord(Mod);
        var name = _cursor.ExpectName(Expectations.ModuleName);
        var provides = _cursor.Current.Is(Provides) ? _cursor.Take() : null;
        var module = new ModuleDecl(File, mod, name, provides, provides is null ? null : _cursor.ExpectName(Expectations.EffectName));
        var items = new List<Item>();
        while (_cursor.Current.Kind != TokenKind.EndOfFile)
        {
            items.Add(_declarations.Parse());
        }

        return new SourceFile(File, module, items, _cursor.Current);
    }

    private ConfigFile ParseConfigFile()
    {
        var keyword = _cursor.ExpectWord(ConfigWord);
        var open = _cursor.Expect(OpenBrace);
        var bindings = new List<ConfigBinding>();
        while (!_cursor.Current.Is(CloseBrace))
        {
            bindings.Add(new ConfigBinding(File, _cursor.ExpectName(Expectations.EffectName), _cursor.Expect(Answers),
                _cursor.ExpectName(Expectations.ModuleName)));
        }

        var close = _cursor.Take();
        return new ConfigFile(File, keyword, open, bindings, close,
            _cursor.Current.Kind == TokenKind.EndOfFile ? _cursor.Current : throw _cursor.Unexpected(Expectations.EndOfFile));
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
            else if (_cursor.Current.Is(For))
            {
                statements.Add(new ForStatement(File, ParseFor(), ParseBlock()));
            }
            else if (_cursor.Current.Is(If))
            {
                tail = ParseIf(statements);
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

    /// <summary>
    /// An `if` that opens a statement. Before the block's `}` it is the block's tail; anywhere else it is a statement,
    /// added to <paramref name="statements"/>, and no tail.
    /// </summary>
    private IfExpression? ParseIf(List<Statement> statements)
    {
        var conditional = _expressions.ParseIf();
        if (_cursor.Current.Is(CloseBrace))
        {
            return conditional;
        }

        statements.Add(new IfStatement(File, conditional));
        return null;
    }

    private LetStatement ParseLet()
    {
        var let = _cursor.Take();
        var mut = _cursor.Current.Is(Mut) ? _cursor.Take() : null;
        return new LetStatement(File, let, mut, _cursor.ExpectName(Expectations.BindingName), _cursor.Expect(Colon),
            _types.ParseType(), _cursor.Expect(EqualsSign), _expressions.Parse(), _cursor.Expect(Semicolon));
    }

    /// <summary>`for n in l` or `for (n, i) in l`, the head of a `for` loop and of a comprehension.</summary>
    private ForClause ParseFor()
    {
        var forWord = _cursor.Take();
        var open = _cursor.TakeIf(OpenParen);
        var value = new LoopVariable(File, _cursor.ExpectName(Expectations.BindingName));
        var comma = open is null ? null : _cursor.Expect(Comma);
        var index = comma is null ? null : new LoopVariable(File, _cursor.ExpectName(Expectations.BindingName));
        var close = open is null ? null : _cursor.Expect(CloseParen);
        return new ForClause(File, forWord, open, value, comma, index, close, _cursor.ExpectWord(In), _expressions.Parse());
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
