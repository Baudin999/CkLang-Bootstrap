namespace CkLang.Compiler.Mir;

/// <summary>
/// The float of the local it is assigned to that equals the integer <see cref="Integer"/> exactly: what `::&lt;f64&gt;`
/// makes of an integer. The checker lets only an integer type whose every value the float type holds exactly convert,
/// so no rounding happens.
/// </summary>
public sealed record MirToFloat(MirOperand Integer) : MirRvalue
{
    public override T Accept<T>(IMirRvalueVisitor<T> visitor) => visitor.VisitToFloat(this);
}
