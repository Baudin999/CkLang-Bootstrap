namespace CkLang.Compiler.Foundation;

/// <summary>Whose fault a diagnostic is. What the error is stays with its code.</summary>
public enum DiagnosticKind
{
    /// <summary>The program's: it breaks a rule of the language, or asks what this compiler does not deliver yet.</summary>
    Program,

    /// <summary>The compiler's: it reached a state it should never reach, a defect to fix in the compiler.</summary>
    Compiler,
}
