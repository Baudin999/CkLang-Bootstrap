using System.Collections.Concurrent;
using System.Reflection;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The rule every node of a HIR keeps: each <see cref="Slot{T}"/> it holds is among the slots it lists to the phases
/// that seal them, so no slot escapes its seal unwritten. It reads the slots a node holds by reflection, from its
/// fields and those of every class it derives from, so a slot added without listing it breaks the rule. The gate holds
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
        return Fields.GetOrAdd(node.GetType(), SlotFields)
            .Where(field => !listed.Contains(field.GetValue(node)!))
            .Select(field => $"{node.GetType().Name}.{field.Name} holds a slot that {node.GetType().Name} does not list, so no phase seals it");
    }

    /// <summary>Every field of <paramref name="kind"/> and of each class it derives from that holds a slot.</summary>
    private static IReadOnlyList<FieldInfo> SlotFields(Type kind)
    {
        var fields = new List<FieldInfo>();
        for (var type = kind; type is not null; type = type.BaseType)
        {
            fields.AddRange(type.GetFields(BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly)
                .Where(field => field.FieldType.IsGenericType && field.FieldType.GetGenericTypeDefinition() == typeof(Slot<>)));
        }

        return fields;
    }
}
