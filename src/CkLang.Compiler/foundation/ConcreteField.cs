namespace CkLang.Compiler.Foundation;

/// <summary>One field of a record: its name and its type.</summary>
public sealed record ConcreteField(string Name, TypeId Type);
