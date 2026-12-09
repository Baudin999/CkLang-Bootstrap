namespace CkLang.Compiler.Foundation;

/// <summary>
/// A concrete type of the program that names it: type i is the program's <c>TypeTable[i]</c>. Two types are the same
/// exactly when their ids are equal, so `String&lt;size: 2&gt;` and `String&lt;size: 3&gt;` have two.
/// </summary>
public readonly record struct TypeId(int Index);
