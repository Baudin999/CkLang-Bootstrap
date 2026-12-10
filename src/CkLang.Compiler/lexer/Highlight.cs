using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Lexer;

/// <summary>One stretch of a source file and the class a reader colours it by.</summary>
public readonly record struct Highlight(TextSpan Span, HighlightClass Class);
