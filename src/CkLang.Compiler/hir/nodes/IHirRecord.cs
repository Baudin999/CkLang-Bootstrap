using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>What declares fields: a <see cref="HirRecordDecl"/>, or a <see cref="HirVariant"/> of a data type.</summary>
public interface IHirRecord
{
    public Token Name { get; }

    /// <summary>Where it is declared.</summary>
    public HirSpan Span { get; }

    /// <summary>Its fields, or null for a variant that writes none.</summary>
    public HirParameterList<HirFieldDecl>? Fields { get; }
}
