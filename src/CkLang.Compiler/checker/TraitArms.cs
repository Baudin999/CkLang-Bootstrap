using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The traits each arm or `is` test names on a type parameter guarded by a union of traits, as `Area and Sides`, and
/// whether a concrete type has them all, which <paramref name="roster"/> answers from its impls.
/// </summary>
public sealed class TraitArms(TraitRoster roster)
{
    private readonly NodeTable<MatchPattern, IReadOnlyList<TraitDecl>> _named = new();

    /// <summary>Records the traits <paramref name="pattern"/> names and answers them.</summary>
    public IReadOnlyList<TraitDecl> Note(MatchPattern pattern, IReadOnlyList<TraitDecl> traits) => _named.Note(pattern, traits);

    /// <summary>Whether <paramref name="pattern"/> names traits; `_` names none.</summary>
    public bool Has(MatchPattern pattern) => _named.Has(pattern);

    public IReadOnlyList<TraitDecl> Of(MatchPattern pattern) => _named.Of(pattern);

    /// <summary>Whether <paramref name="at"/> has an impl of each trait <paramref name="pattern"/> names.</summary>
    public bool HeldAt(MatchPattern pattern, CkType at) => _named.Of(pattern).All(trait => roster.Impl(trait.Name.Text, at) is not null);
}
