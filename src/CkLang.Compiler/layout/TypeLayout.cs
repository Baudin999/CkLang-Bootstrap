namespace CkLang.Compiler.Layout;

/// <summary>How many bytes a value of one type takes, and the alignment its address keeps.</summary>
public record TypeLayout(int Size, int Alignment);
