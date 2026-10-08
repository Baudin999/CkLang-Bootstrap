using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Flow;

/// <summary>
/// Which arm each specialisation takes: the lines `ckc flow` prints after the calls, one per `where` of an arm per
/// specialisation of its function, as `describe 12:17 where T is Area  holds at T = Rect` or `fails at T = i64`. An
/// arm whose test fails is dead in that specialisation. An impl added anywhere can change which arm runs, and these
/// lines show it.
/// </summary>
public static class TestFlow
{
    private const string Separator = ", ";

    public static IEnumerable<string> Lines(CheckedProgram program) =>
        program.Calls.Tests.SelectMany(entry => program.Calls.Specialisations(entry.Caller, program)
            .Select(pinned => Line(entry.Caller, entry.Test, pinned, program)));

    private static string Line(FnDecl caller, TypeTest test, IReadOnlyList<CkType> pinned, CheckedProgram program)
    {
        var where = test.Test;
        var (line, column) = where.File.Position(where.Span.Start);
        var holds = program.Admits(where, Substitution.Of(test.Parameter, caller, pinned)) ? "holds" : "fails";
        var at = string.Join(Separator, program.Roster.TypeParameters(caller).Zip(pinned).Select(pair => $"{pair.First.Name.Text} = {pair.Second}"));
        return $"{caller.Name.Text} {line}:{column} {where.File.Slice(where.Span)}  {holds} at {at}";
    }
}
