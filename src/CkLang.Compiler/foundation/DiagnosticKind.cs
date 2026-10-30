namespace CkLang.Compiler.Foundation;

/// <summary>Whose fault a diagnostic is, and whether it fails the compile. What the error is stays with its code.</summary>
public enum DiagnosticKind
{
    /// <summary>The program's: it breaks a rule of the language, or asks what this compiler does not deliver yet.</summary>
    Program,

    /// <summary>The compiler's: it reached a state it should never reach, a defect to fix in the compiler.</summary>
    Compiler,

    /// <summary>
    /// The program's, and it fails nothing: the program builds, and what it does there may fail at run time, where the
    /// Laws want it dealt with. Every warning is a migration state, whose rule ends as an error of <see
    /// cref="Program"/>.
    /// </summary>
    Warning,
}
