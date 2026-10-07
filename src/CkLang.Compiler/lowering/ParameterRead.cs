using System.Collections.Immutable;
using CkLang.Compiler.Checker;
using CkLang.Compiler.Parser.Ast;

namespace CkLang.Compiler.Lowering;

/// <summary>
/// What a parameter of a substituted leaf reads: the <see cref="Slot"/> its call bound it to once, or else its
/// <see cref="Argument"/>, lowered anew at each read as <see cref="Type"/> in the scope of the call, never in the
/// leaf's: the instance <see cref="Prefix"/> with <see cref="Reads"/> bound.
/// </summary>
public sealed record ParameterRead(LoweredValue? Slot, Expression Argument, CkType Type, string Prefix,
    ImmutableDictionary<Node, ParameterRead> Reads);
