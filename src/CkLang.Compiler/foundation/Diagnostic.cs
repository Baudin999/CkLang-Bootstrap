namespace CkLang.Compiler.Foundation;

/// <summary>
/// One error, first class: where it is, what is wrong, and what to do about it.
/// <see cref="Code"/> is set only where the book names one; the rest are known by their message.
/// </summary>
public sealed record Diagnostic(SourceText Source, TextSpan Span, string? Code, string Message, string Help);
