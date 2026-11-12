using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Mir;

/// <summary>
/// A function value a call passes for a parameter of type `Fn`, a closure of <see cref="Type"/>: what it captures, in
/// order, each a word read where it lies, the address where a value stored in bytes lies, or a function value it reads
/// itself. A function passed by its name captures nothing. Only a call's argument is one, and only before closure
/// conversion, which spreads it into the words it carries.
/// </summary>
public sealed record MirClosure(TypeId Type, IReadOnlyList<MirOperand> Captures) : MirOperand
{
    public override T Accept<T>(IMirOperandVisitor<T> visitor) => visitor.VisitClosure(this);
}
