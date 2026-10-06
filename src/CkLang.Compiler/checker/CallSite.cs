using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// One call the checker read. An operation's call records its provider's function as the callee, so flow and lowering
/// never see effects.
/// </summary>
public sealed record CallSite(FnDecl Caller, CallExpression Call, FnDecl Callee, Provided? Through);
