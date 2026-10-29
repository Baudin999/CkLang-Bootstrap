using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The driver's edge around each phase. A phase that cannot go on from a refusal reports it into the sink and stops
/// with a <see cref="ReportedRefusal"/>, and the boundary answers null for it. Anything else a phase throws is a
/// defect of the compiler: the boundary reports it into the same sink, of the kind <see cref="DiagnosticKind.Compiler"/>,
/// at the node the phase marked as worked on, and answers null too. Only an error with no place in a source file, a
/// <see cref="CompilerException"/> or an <see cref="IOException"/>, goes through to the CLI.
/// </summary>
public static class Boundary
{
    /// <summary>What <paramref name="phase"/> answers, or null when it stopped, every reason in <paramref name="sink"/>.</summary>
    public static T? Run<T>(ErrorSink sink, Func<T?> phase)
        where T : class
    {
        sink.Working(null);
        try
        {
            return phase();
        }
        catch (ReportedRefusal) when (sink.Failed)
        {
            return null;
        }
        catch (Exception defect) when (defect is not CompilerException and not IOException)
        {
            sink.Report(defect);
            return null;
        }
    }
}
