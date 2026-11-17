using System.Collections.Concurrent;
using System.Diagnostics.CodeAnalysis;
using System.Reflection;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The rule every node of a HIR keeps: each <see cref="Slot{T}"/> it holds is among the slots it lists to the phases
/// that seal them, so no slot escapes its seal unwritten. It reads the slots a node holds by reflection, from its
/// fields and those it inherits that are not private, so a slot added without listing it breaks the rule. A slot field
/// stays public or protected: HirNode asks the trimmer to keep the fields of every node, and a private slot of a base
/// class is out of this rule's sight. The gate holds
/// every HIR it builds to it, the stdlib's units included.
/// </summary>
public static class SlotRule
{
    /// <summary>The fields of each kind of node that hold a slot, read once per kind.</summary>
    private static readonly ConcurrentDictionary<Type, IReadOnlyList<FieldInfo>> Fields = new();

    /// <summary>One line per kind of node of <paramref name="program"/> and slot it holds without listing it, naming both.</summary>
    public static IEnumerable<string> Violations(HirProgram program) => program.Roots.SelectMany(Within).Distinct(StringComparer.Ordinal);

    private static IEnumerable<string> Within(HirNode node) => Unlisted(node).Concat(node.Children.SelectMany(Within));

    private static IEnumerable<string> Unlisted(HirNode node)
    {
        var listed = node.Listed.ToHashSet(ReferenceEqualityComparer.Instance);
        return SlotsOf(node.GetType())
            .Where(field => !listed.Contains(field.GetValue(node)!))
            .Select(field => $"{node.GetType().Name}.{field.Name} holds a slot that {node.GetType().Name} does not list, so no phase seals it");
    }

    /// <summary>The slot fields of <paramref name="kind"/>, read once per kind.</summary>
    private static IReadOnlyList<FieldInfo> SlotsOf([DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicFields | DynamicallyAccessedMemberTypes.NonPublicFields)] Type kind)
    {
        if (Fields.TryGetValue(kind, out var known))
        {
            return known;
        }

        var slots = SlotFields(kind);
        Fields[kind] = slots;
        return slots;
    }

    /// <summary>Every field of <paramref name="kind"/>, its own and the ones it inherits that are not private, that holds a slot.</summary>
    private static List<FieldInfo> SlotFields([DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicFields | DynamicallyAccessedMemberTypes.NonPublicFields)] Type kind)
    {
        var fields = kind.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic);
        return [.. fields.Where(field => field.FieldType.IsGenericType && field.FieldType.GetGenericTypeDefinition() == typeof(Slot<>))];
    }
}
