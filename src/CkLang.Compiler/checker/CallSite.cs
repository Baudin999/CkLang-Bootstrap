using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// One call the checker read. An operation's call records its provider's function as the callee, and a trait method's
/// call its impl's method, so flow and lowering see neither effects nor traits. <see cref="Arguments"/> holds the value
/// of each of the callee's parameters, in order. A call to a parameter of type `Fn`, `keep(n)`, is a site of each
/// function passed to it, and names that parameter in <see cref="Applied"/>.
/// </summary>
public sealed record CallSite(FnDecl Caller, CallExpression Call, FnDecl Callee, Provided? Through, IReadOnlyList<Expression> Arguments,
    Parameter? Applied = null);
