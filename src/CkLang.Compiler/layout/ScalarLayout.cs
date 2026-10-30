namespace CkLang.Compiler.Layout;

/// <summary>An integer, a Bool or a float: one scalar, which one register holds. A value of any other layout is copied.</summary>
public sealed record ScalarLayout(int Size, int Alignment) : TypeLayout(Size, Alignment);
