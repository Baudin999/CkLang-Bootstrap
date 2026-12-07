using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Mir;

namespace CkLang.Compiler.ToMir;

/// <summary>
/// The static objects of the program as they are built: one for each constant stored in bytes that a function reads,
/// made the first time a function reads it, so every reader of the constant addresses the one object.
/// </summary>
public sealed class StaticTable
{
    private readonly Dictionary<HirConst, MirStaticId> _ids = new(ReferenceEqualityComparer.Instance);
    private readonly List<MirStatic> _statics = [];

    /// <summary>Every object made so far, object i being <c>Table[i]</c>.</summary>
    public IReadOnlyList<MirStatic> Table => _statics;

    /// <summary>The id of the object that holds <paramref name="constant"/>, which <paramref name="make"/> builds when this is the first read.</summary>
    public MirStaticId Of(HirConst constant, Func<MirStatic> make)
    {
        if (_ids.TryGetValue(constant, out var known))
        {
            return known;
        }

        var id = new MirStaticId(_statics.Count);
        _statics.Add(make());
        _ids[constant] = id;
        return id;
    }
}
