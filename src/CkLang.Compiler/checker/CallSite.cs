using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>One call the checker read: the function it lies in, the call, and the function it reaches.</summary>
public sealed record CallSite(FnDecl Caller, CallExpression Call, FnDecl Callee);
