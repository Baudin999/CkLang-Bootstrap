namespace CkLang.Compiler.Lexer;

/// <summary>
/// Every structural word and glyph the core lexer and parser recognise, named once. Later these come from
/// Grammar.ckx; until then this is the one place they are spelled. Operator glyphs are not here: Operators.ck in the
/// stdlib declares them.
/// </summary>
public static class Syntax
{
    public const string Mod = "mod";
    public const string Fn = "fn";

    /// <summary>`test fn name() -> Unit { … }`, a function `ckc test` runs as a root entry of its own run.</summary>
    public const string TestWord = "test";
    public const string Const = "const";
    public const string Let = "let";
    public const string Mut = "mut";
    public const string While = "while";

    /// <summary>`fn rec&lt;N&gt; name`, the bound of a function that calls itself.</summary>
    public const string Rec = "rec";
    public const string With = "with";
    public const string Record = "record";

    /// <summary>`data Shape { | Circle { r: Int } | Square { side: Int } }`, a union over records.</summary>
    public const string Data = "data";
    public const string EffectWord = "effect";
    public const string Provides = "provides";

    /// <summary>
    /// `config { effects: [ … ], actors: [ … ] }`, the one value of a config file, of the record `Config` the compiler
    /// declares for it, written as the fields of a record literal after the word.
    /// </summary>
    public const string ConfigWord = "config";

    /// <summary>
    /// `mock { let mut lines: … = …; fn line(…) … }`, the stand-in a provider holds beside its real operations, which a
    /// test's run calls; a test reads its state as `StdioConsole::mock.lines`.
    /// </summary>
    public const string Mock = "mock";

    /// <summary>
    /// `actor Tally { let mut count: Int = 0; fn start() … fn receive&lt;Add, 64&gt;(m: Add) … }`: a type of its own
    /// whose functions share its fields, which the Supervisor starts, serves and stops. The HIR desugars it.
    /// </summary>
    public const string ActorWord = "actor";

    // The words of the declarations and of `if`. The parser reads them in every file.
    public const string Trait = "trait";
    public const string Impl = "impl";
    public const string TypeWord = "type";
    public const string Newtype = "newtype";
    public const string Operator = "operator";
    public const string Composes = "composes";

    /// <summary>
    /// `newtype Meters = Int derive(Add, Sub, Ord)`: the traits of its representation a newtype inherits, each impl read
    /// at the newtype. A newtype that writes none inherits nothing.
    /// </summary>
    public const string Derive = "derive";

    /// <summary>`derive(*)`, the spelling of the one token of <see cref="TokenKind.DeriveAll"/>.</summary>
    public const string DeriveAll = "derive(*)";
    public const string Precedence = "precedence";
    public const string Infix = "infix";
    public const string Prefix = "prefix";
    public const string Where = "where";
    public const string Is = "is";
    public const string Or = "or";

    /// <summary>`and` in a guard, which gives both traits it joins; no keyword yet.</summary>
    public const string And = "and";

    /// <summary>`not` after `is`, which negates a type test, as in `s is not P`; no keyword, and never an operator on a value.</summary>
    public const string Not = "not";
    public const string If = "if";
    public const string Else = "else";

    /// <summary>The two values of Bool.</summary>
    public const string True = "true";
    public const string False = "false";

    /// <summary>`match o { | Some(v) =&gt; v | None =&gt; 0 }`: `|` starts each arm, and `=&gt;` opens its body.</summary>
    public const string Match = "match";

    /// <summary>`await Supervisor::send&lt;Store&gt;(m)`: the call waits for the answer of the send, in a receive alone.</summary>
    public const string Await = "await";

    /// <summary>The name a binding takes when no code reads it, as in `| Some(_) =&gt;`.</summary>
    public const string Discard = "_";

    // The words of a `for` loop and of a list comprehension, `[for n in l => n * 2]`.
    public const string For = "for";
    public const string In = "in";

    /// <summary>The module that alone may name a machine instruction.</summary>
    public const string FloorModule = "Floor";

    /// <summary>The one attribute of a Floor leaf of the kernel, the number of the syscall it makes, as `fn leaf { syscall: N } (…)`.</summary>
    public const string Syscall = "syscall";

    /// <summary>The one attribute of a distinct type of the kernel whose bytes the kernel reads up to a 0 byte, as `newtype KernelPath { terminated: true } = String&lt;size: 64&gt;`.</summary>
    public const string Terminated = "terminated";

    /// <summary>The stdlib's effect a program guards itself with, `Assert::that(condition)`, which every test's row has.</summary>
    public const string AssertEffect = "Assert";

    public const string Arrow = "->";

    /// <summary>`Fn(Int) -> Bool`, the type of a lambda, which only a function's parameter has.</summary>
    public const string FnType = "Fn";

    /// <summary>`=>` in a list comprehension, before the element each iteration writes, and in a lambda and a match arm, before its body.</summary>
    public const string Yields = "=>";

    public const string OpenBrace = "{";
    public const string CloseBrace = "}";
    public const string OpenParen = "(";
    public const string CloseParen = ")";
    public const string OpenBracket = "[";
    public const string CloseBracket = "]";
    public const string Less = "<";
    public const string Greater = ">";
    public const string Semicolon = ";";
    public const string Colon = ":";
    public const string PathSeparator = "::";

    /// <summary>The path that names <paramref name="member"/> of <paramref name="owner"/>, as in `Shape::Circle`.</summary>
    public static string Path(string owner, string member) => $"{owner}{PathSeparator}{member}";

    /// <summary>The path of <paramref name="names"/>, each joined to the one before it, as in `Game::Net::Socket`.</summary>
    public static string Path(IReadOnlyList<string> names) => string.Join(PathSeparator, names);

    /// <summary>Opens a coercion, `value::&lt;T&gt;`: one glyph, so the lexer tells it from a path's `::` once.</summary>
    public const string CoercionOpen = "::<";
    public const string Dot = ".";
    public const string Comma = ",";

    /// <summary>`|` starts each variant of a `data` declaration, and each arm of a `match`.</summary>
    public const string Bar = "|";

    /// <summary>
    /// `a |&gt; f |&gt; (n: Int) =&gt; n * 2`, the pipe: each step takes the sides of the value coming down that its
    /// parameter names, and the other sides skip the rest of the chain. It binds looser than any operator and than `=&gt;`.
    /// </summary>
    public const string Pipe = "|>";
    public const string EqualsSign = "=";

    /// <summary>
    /// The sign of a negative integer literal, `-128`, the grammar's own glyph, whether or not Operators.ck also
    /// declares it as prefix and infix minus; and the subtraction of a size a type takes, `64 - n` of `List&lt;T, size:
    /// 64 - n&gt;`.
    /// </summary>
    public const string Minus = "-";

    /// <summary>
    /// `+`, `-` and `*` join the numbers of a size a type takes, `n + m` of `List&lt;T, size: n + m&gt;` and `w * h` of
    /// `List&lt;T, size: w * h&gt;`, at the precedence Operators.ck declares for each as an infix operator. The grammar
    /// reads `/` only to refuse it: sizes have no division.
    /// </summary>
    public const string Plus = "+";

    /// <inheritdoc cref="Plus"/>
    public const string Times = "*";

    /// <inheritdoc cref="Plus"/>
    public const string Divide = "/";

    public const string LineComment = "//";
    public const char Quote = '"';
    public const char Apostrophe = '\'';
    public const char Escape = '\\';
    public const char NewLine = '\n';
    public const char Underscore = '_';

    /// <summary>Every word the grammar reads, none of which names a binding, a type or a field.</summary>
    public static IReadOnlySet<string> Keywords { get; } = new HashSet<string>(
    [
        Mod, Fn, TestWord, Const, Let, Mut, While, Rec, With, Record, Data, EffectWord, Provides, ConfigWord, Mock, ActorWord, Trait, Impl,
        TypeWord, Newtype, Operator, Composes, Derive, Where, Is, Or, If, Else, True, False, Match, For, In, Await,
    ], StringComparer.Ordinal);

    public static IReadOnlyList<string> Punctuation { get; } =
    [
        Arrow, Yields, OpenBrace, CloseBrace, OpenParen, CloseParen, OpenBracket, CloseBracket, Less, Greater, Semicolon,
        Colon, PathSeparator, CoercionOpen, Dot, Comma, Bar, Pipe, EqualsSign, Plus, Minus, Times, Divide,
    ];
}
