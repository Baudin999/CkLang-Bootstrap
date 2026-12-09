using CkLang.Compiler.Checker;
using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Driver;

/// <summary>The driver's run of a check's steps: the stdlib's once, and each project's.</summary>
public static class CheckSteps
{
    /// <summary>
    /// Runs every step of <paramref name="steps"/> in <paramref name="pass"/>, each marked as worked on at the tree it
    /// reads, then ends the pass. A step that stops on a refusal is abandoned, and the pass goes on with the next. A
    /// step that stops on a refusal reported already, while <paramref name="sink"/> holds none, is a defect of the
    /// checker.
    /// </summary>
    public static void Run(Checking pass, IEnumerable<Checking.Step> steps, ErrorSink sink)
    {
        foreach (var step in steps)
        {
            var outer = sink.Working;
            try
            {
                sink.Within(step.Tree?.Id, step.Run);
            }
            catch (ReportedRefusal stopped)
            {
                sink.Restore(outer);
                if (!sink.Failed)
                {
                    throw new InvalidOperationException("a step stopped on a refusal reported already, and none is reported", stopped);
                }

                pass.Refused(step);
            }
        }

        pass.End();
    }
}
