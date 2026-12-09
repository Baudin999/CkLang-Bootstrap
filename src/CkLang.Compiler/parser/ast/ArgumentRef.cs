using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>
/// What one type argument writes: a type, <see cref="TypeRef"/>, an integer size, <see cref="SizeRef"/>, a text,
/// <see cref="TextRef"/>, an operation on two sizes, <see cref="SizeOperationRef"/>, or a size in parentheses,
/// <see cref="GroupedSizeRef"/>.
/// </summary>
public abstract class ArgumentRef(SourceText file) : Node(file);
