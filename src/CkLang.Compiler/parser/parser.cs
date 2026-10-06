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
    private const string PlacementHelp = "The parser stops at the first token it cannot place.";

    private readonly SourceText _file;
    private readonly IReadOnlyList<Token> _tokens;
    private readonly OperatorTable _operators;
    private int _at;

    private SourceParser(SourceText file, IReadOnlyList<Token> tokens, OperatorTable operators)
    {
        _file = file;
        _tokens = tokens;
        _operators = operators;
    }

    private Token Current => _tokens[_at];

    public static SourceFile Parse(SourceText file, LexerRules rules, OperatorTable operators) =>
        new SourceParser(file, CoreLexer.Lex(file, rules), operators).ParseFile();

    private SourceFile ParseFile()
    {
        var module = new ModuleDecl(_file, ExpectWord(Mod), ExpectName(Expectations.ModuleName));
        var items = new List<Item>();
        while (Current.Kind != TokenKind.EndOfFile)
        {
            items.Add(ParseItem());
        }

        return new SourceFile(_file, module, items, Current);
    }

    private Item ParseItem()
    {
        if (Current.Is(Fn))
        {
            return new FnDecl(_file, Take(), ExpectName(Expectations.FunctionName), Expect(OpenParen),
                Expect(CloseParen), Expect(Arrow), ParseType(), ParseBlock());
        }

        if (Current.Is(Const))
        {
            return new ConstDecl(_file, Take(), ExpectName(Expectations.ConstantName), Expect(Colon), ParseType(),
                Expect(EqualsSign), ParseExpression(), Expect(Semicolon));
        }

        throw Unexpected(Expectations.Item);
    }

    private TypeRef ParseType()
    {
        var name = ExpectName(Expectations.TypeName);
        var argument = Current.Is(Less) ? new TypeArgument(_file, Take(), ParseType(), Expect(Greater)) : null;
        return new TypeRef(_file, name, argument);
    }

    private Block ParseBlock()
    {
        var open = Expect(OpenBrace);
        var statements = new List<Statement>();
        Expression? tail = null;
        while (!Current.Is(CloseBrace) && tail is null)
        {
            if (Current.Is(Let))
            {
                statements.Add(ParseLet());
            }
            else if (Current.Is(While))
            {
                statements.Add(ParseWhile());
            }
            else
            {
                var expression = ParseExpression();
                if (Current.Is(With))
                {
                    statements.Add(ParseWithMut(expression));
                }
                else
                {
                    tail = expression;
                }
            }
        }

        return new Block(_file, open, statements, tail, Expect(CloseBrace));
    }

    private LetStatement ParseLet()
    {
        var let = Take();
        var mut = Current.Is(Mut) ? Take() : null;
        return new LetStatement(_file, let, mut, ExpectName(Expectations.BindingName), Expect(Colon), ParseType(),
            Expect(EqualsSign), ParseExpression(), Expect(Semicolon));
    }

    private WhileStatement ParseWhile()
    {
        var keyword = Take();
        if (!Current.Is(Less))
        {
            throw new DiagnosticException(_file, keyword.Span, ErrorCodes.UnboundedWhile,
                "a `while` loop must declare its iteration bound: `while<N>` — there is no unbounded loop; indefinite work is a scheduled actor",
                "Write the most iterations this loop may take, as in `while<16> n < 10 { ... }`.");
        }

        var open = Take();
        var bound = Current.Kind == TokenKind.Integer ? Take() : throw Unexpected(Expectations.IntegerBound);
        return new WhileStatement(_file, keyword, open, bound, Expect(Greater), ParseExpression(), ParseBlock());
    }

    private WithMutStatement ParseWithMut(Expression target) =>
        target is NameExpression name
            ? new WithMutStatement(_file, name, Take(), ExpectWord(Mut), ParseExpression(), Expect(Semicolon))
            : throw new DiagnosticException(target.File, target.Span, "`with mut` writes into a name",
                "Write `name with mut value;`, where name is a `let mut` binding.");

    private Expression ParseExpression() => ParseBinary(0);

    private Expression ParseBinary(int minimum)
    {
        var left = ParsePrimary();
        while (_operators.TryInfix(Current, out var precedence) && precedence >= minimum)
        {
            var op = Take();
            var right = ParseBinary(precedence + 1);
            if (_operators.TryInfix(Current, out var next) && next == precedence)
            {
                throw new DiagnosticException(_file, Current.Span, null,
                    $"`{op.Text}` and `{Current.Text}` share a precedence, and operators do not associate",
                    "Group the chain with parentheses, as in `(a + b) + c`.");
            }

            left = new BinaryExpression(_file, left, op, right);
        }

        return left;
    }

    private Expression ParsePrimary()
    {
        if (Current.Kind == TokenKind.Integer)
        {
            return new IntegerExpression(_file, Take());
        }

        if (Current.Kind == TokenKind.String)
        {
            return new StringExpression(_file, Take());
        }

        if (IsName(Current))
        {
            return new NameExpression(_file, Take());
        }

        return Current.Is(OpenBracket)
            ? new ListExpression(_file, Take(), Expect(CloseBracket))
            : throw Unexpected(Expectations.Expression);
    }

    private static bool IsName(Token token) => token.Kind == TokenKind.Identifier && !Keywords.Contains(token.Text);

    private Token Take() => _tokens[_at++];

    private Token Expect(string glyph) =>
        Current.Kind == TokenKind.Punctuation && Current.Text == glyph ? Take() : throw Unexpected($"`{glyph}`");

    private Token ExpectWord(string word) =>
        Current.Kind == TokenKind.Identifier && Current.Text == word ? Take() : throw Unexpected($"`{word}`");

    private Token ExpectName(string what) => IsName(Current) ? Take() : throw Unexpected(what);

    private DiagnosticException Unexpected(string expected) =>
        new(_file, Current.Span, null,
            $"expected {expected}, found {(Current.Kind == TokenKind.EndOfFile ? Expectations.EndOfFile : $"`{Current.Text}`")}",
            PlacementHelp);
}
