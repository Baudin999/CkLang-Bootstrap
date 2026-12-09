using System.Collections.Concurrent;
using System.Diagnostics.CodeAnalysis;
using System.Reflection;
using System.Runtime.CompilerServices;
using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Hir;

/// <summary>
/// The rule every node of a HIR keeps: each <see cref="Slot{T}"/> it holds is among the slots it lists to the phases
/// that seal them, so no slot escapes its seal unwritten. It reads the slots a node holds by reflection, from the
/// properties and fields of its class and every class it derives from that are not private to a base class, so a slot
/// added without listing it breaks the rule. A slot is a public property. HirNode asks the trimmer to keep those members
/// of every node, which Native AOT needs. The gate holds every HIR it builds to the rule, the stdlib's units included.
/// </summary>
public static class SlotRule
{
    private const BindingFlags Members = BindingFlags.Instance | BindingFlags.Public | BindingFlags.NonPublic;

    /// <summary>The members of each kind of node that hold a slot, read once per kind.</summary>
    private static readonly ConcurrentDictionary<Type, IReadOnlyList<SlotMember>> Known = new();

    /// <summary>One line per kind of node of <paramref name="program"/> and slot it holds without listing it, naming both.</summary>
    public static IEnumerable<string> Violations(HirProgram program) => Unlisted(program).Distinct(StringComparer.Ordinal);

    /// <summary>One line per node of <paramref name="program"/> and slot it holds without listing it, each as the walk finds it.</summary>
    private static IEnumerable<string> Unlisted(HirProgram program)
    {
        foreach (var root in program.Roots)
        {
            foreach (var node in root.Nodes)
            {
                foreach (var line in Unlisted(node))
                {
                    yield return line;
                }
            }
        }
    }

    /// <summary>One line per slot <paramref name="node"/> holds without listing it; a kind that holds none is passed over.</summary>
    private static IEnumerable<string> Unlisted(HirNode node)
    {
        var slots = SlotsOf(node.GetType());
        if (slots.Count == 0)
        {
            yield break;
        }

        var listed = node.Listed;
        foreach (var member in slots)
        {
            // A slot is equal to itself alone, so the few a node lists are searched as they stand, with no set made.
            if (member.Read(node) is not IHirSlot held || !listed.Contains(held))
            {
                var kind = node.GetType().Name;
                yield return $"{kind}.{member.Name} holds a slot that {kind} does not list, so no phase seals it";
            }
        }
    }

    /// <summary>
    /// Every property and field of <paramref name="kind"/> that holds a slot. The backing field of a property is the
    /// property's, so a compiler-generated field is skipped.
    /// </summary>
    private static IReadOnlyList<SlotMember> SlotsOf(
        [DynamicallyAccessedMembers(DynamicallyAccessedMemberTypes.PublicProperties | DynamicallyAccessedMemberTypes.NonPublicProperties
            | DynamicallyAccessedMemberTypes.PublicFields | DynamicallyAccessedMemberTypes.NonPublicFields)] Type kind)
    {
        if (Known.TryGetValue(kind, out var known))
        {
            return known;
        }

        var found = new List<SlotMember>();
        foreach (var property in kind.GetProperties(Members))
        {
            if (IsSlot(property.PropertyType) && property.GetIndexParameters().Length == 0)
            {
                found.Add(new SlotMember(property.Name, property.GetValue));
            }
        }

        foreach (var field in kind.GetFields(Members))
        {
            if (IsSlot(field.FieldType) && !Attribute.IsDefined(field, typeof(CompilerGeneratedAttribute)))
            {
                found.Add(new SlotMember(field.Name, field.GetValue));
            }
        }

        Known[kind] = found;
        return found;
    }

    private static bool IsSlot(Type type) => type.IsGenericType && type.GetGenericTypeDefinition() == typeof(Slot<>);

    private readonly record struct SlotMember(string Name, Func<object?, object?> Read);
}
