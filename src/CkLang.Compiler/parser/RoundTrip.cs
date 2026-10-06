using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Parser;

/// <summary>Checks the round trip: the file prints back to its exact bytes, and every node's text equals its source.</summary>
public static class RoundTrip
{
    /// <summary>Null when the round trip is exact, else what broke it.</summary>
    public static string? Verify(SourceFile file)
    {
        var printed = file.ToString();
        var original = file.File.Text;
        if (printed == original)
        {
            return Walk(file);
        }

        var at = 0;
        while (at < printed.Length && at < original.Length && printed[at] == original[at])
        {
            at++;
        }

        var (line, column) = file.File.Position(Math.Min(at, original.Length));
        return $"{file.File.Path}:{line}:{column}: the printed tree differs from the file here";
    }

    private static string? Walk(Node node)
    {
        if (node.Source != node.ToString())
        {
            var (line, column) = node.File.Position(node.FullSpan.Start);
            return $"{node.File.Path}:{line}:{column}: {node.GetType().Name} prints text that differs from its source";
        }

        return node.Parts().OfType<Node>().Select(Walk).FirstOrDefault(failure => failure is not null);
    }
}
