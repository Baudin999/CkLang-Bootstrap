using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>
/// The driver's edge around each phase. A phase that cannot go on from a refusal reports it into the sink and stops
/// with a <see cref="ReportedRefusal"/>, and the boundary answers null for it. A failing read of a file is an error of
/// the program with no place in a source file, reported so. Anything else a phase throws is a defect of the compiler:
/// the boundary reports it into the same sink, of the kind <see cref="DiagnosticKind.Compiler"/>, at the node the phase
/// was working on, and answers null too. It restores the node worked on around the phase, so nothing after it reads a
/// node of the phase.
/// </summary>
public static class Boundary
{
    /// <summary>What <paramref name="phase"/> answers, or null when it stopped, every reason in <paramref name="sink"/>.</summary>
    public static T? Run<T>(ErrorSink sink, Func<T?> phase)
        where T : class
    {
        var outer = sink.Working;
        try
        {
            return sink.Within(null, phase);
        }
        catch (ReportedRefusal) when (sink.Failed)
        {
            return null;
        }
        catch (IOException failed)
        {
            sink.Report(failed.Message);
            return null;
        }
        catch (Exception defect)
        {
            sink.Report(defect, sink.Working);
            return null;
        }
        finally
        {
            sink.Restore(outer);
        }
    }

    /// <summary>What <paramref name="phase"/> answers, a value, or null when it stopped, as above.</summary>
    public static T? Value<T>(ErrorSink sink, Func<T?> phase)
        where T : struct => Run(sink, () => phase() is { } answer ? new Box<T>(answer) : null)?.Held;

    private sealed record Box<T>(T Held);
}
