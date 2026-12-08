using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// A type written in source: a type by its name, <see cref="NamedTypeRef"/>, a union of types joined by `or`,
/// <see cref="UnionTypeRef"/>, or a type in parentheses, <see cref="GroupedTypeRef"/>.
/// </summary>
public abstract class TypeRef(SourceText file) : ArgumentRef(file);
