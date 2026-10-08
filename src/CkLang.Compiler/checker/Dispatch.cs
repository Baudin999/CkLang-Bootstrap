using CkLang.Compiler.Lexer;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Checker;

/// <summary>
/// `t.area()` on a `T` its guard gives <paramref name="Trait"/>: the call names <paramref name="Method"/> on a receiver
/// that <paramref name="Receives"/>, a type that holds a type parameter. It has no impl until a specialisation pins the
/// type parameter, and then the one impl of the trait at the concrete receiver answers it, as on a concrete value. No
/// table of methods is kept at run time.
/// </summary>
public sealed record Dispatch(TraitDecl Trait, Token Method, CkType Receives);
