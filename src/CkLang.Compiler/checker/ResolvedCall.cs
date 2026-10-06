using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// The function a call reaches, who answers it when the written callee does not say, and the value of each parameter
/// in order: a method on a value takes its receiver first. The first <see cref="Typed"/> values were typed to find the
/// function, so only the rest are fitted to their parameters.
/// </summary>
public sealed record ResolvedCall(FnDecl Function, Provided? Through, IReadOnlyList<Expression> Arguments, int Typed);
