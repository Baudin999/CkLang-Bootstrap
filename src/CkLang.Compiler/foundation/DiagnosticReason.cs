namespace CkLang.Compiler.Foundation;

/// <summary>
/// One fact a <see cref="Diagnostic"/> rests on, in <see cref="Words"/>: what the compiler knew that led to it, as a
/// test before a claim that bounds its value. <see cref="At"/> names where the source states it, which the
/// <see cref="ErrorSink"/> resolves, or is null for a fact no place states, as the values a type declares.
/// </summary>
public sealed record DiagnosticReason(SourceId? At, string Words);
