using CkLang.Compiler.Foundation;
using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Symbols;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What a constant's value reads of other constants. A value is known at compile time, so a constant cannot read
/// itself, directly or through the constants its value reads: such a constant has no value. A constant is checked after
/// the constants it reads, so the type of each read is settled when it is read.
/// </summary>
public static class ConstantReads
{
    /// <summary>Refuses <paramref name="constant"/> at the first read of its value that leads back to it.</summary>
    public static void Require(HirConst constant, HirPhase phase, ErrorSink sink)
    {
        foreach (var (node, first) in Of(constant, phase))
        {
            if (first == constant || Reaches(first, constant, phase))
            {
                throw Refuse.At(sink, node.Span, $"the constant `{constant.Name.Text}` reads itself, so it has no value",
                    "Give the constant a value that does not depend on itself.", ErrorCodes.ConstantCycle);
            }
        }
    }

    /// <summary><paramref name="constants"/>, each after the constants its value reads; a cycle keeps its order of declaration.</summary>
    public static IEnumerable<HirConst> Ordered(IEnumerable<HirConst> constants, HirPhase phase)
    {
        var done = new HashSet<HirConst>(ReferenceEqualityComparer.Instance);
        var ordered = new List<HirConst>();
        foreach (var constant in constants)
        {
            Visit(constant, phase, done, ordered);
        }

        return ordered;
    }

    private static void Visit(HirConst constant, HirPhase phase, HashSet<HirConst> done, List<HirConst> ordered)
    {
        if (!done.Add(constant))
        {
            return;
        }

        foreach (var (_, read) in Of(constant, phase))
        {
            Visit(read, phase, done, ordered);
        }

        ordered.Add(constant);
    }

    /// <summary>Whether the value of <paramref name="from"/> reads <paramref name="target"/>, directly or through the constants it reads.</summary>
    private static bool Reaches(HirConst from, HirConst target, HirPhase phase)
    {
        var seen = new HashSet<HirConst>(ReferenceEqualityComparer.Instance) { from };
        var pending = new Stack<HirConst>([from]);
        while (pending.TryPop(out var current))
        {
            foreach (var (_, read) in Of(current, phase))
            {
                if (read == target)
                {
                    return true;
                }

                if (seen.Add(read))
                {
                    pending.Push(read);
                }
            }
        }

        return false;
    }

    /// <summary>Each constant the value of <paramref name="constant"/> reads, with the node that reads it.</summary>
    private static IEnumerable<(HirNode Node, HirConst Read)> Of(HirConst constant, HirPhase phase)
    {
        foreach (var node in constant.Value.Nodes)
        {
            if (node is HirName name && Named.Of(name, phase) is ConstSymbol named)
            {
                yield return (node, named.Const);
            }
            else if (node is HirPath path && Named.Constant(path) is { } read)
            {
                yield return (node, read);
            }
        }
    }
}
