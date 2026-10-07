namespace CkLang.Compiler.Layout;

/// <summary>An integer or Bool: one scalar, which a word holds. A value of any other layout is copied.</summary>
public sealed record ScalarLayout(int Size, int Alignment) : TypeLayout(Size, Alignment);
