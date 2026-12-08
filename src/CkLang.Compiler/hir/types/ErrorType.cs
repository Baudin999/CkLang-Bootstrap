namespace CkLang.Compiler.Hir.Types;

/// <summary>
/// The type of what the checker refused, or of a name the resolver refused: it holds where a type could not be settled,
/// and the refusal that says why is reported already, once. A rule that meets it refuses nothing more, so one refusal
/// never cascades. A refused program never reaches layout or lowering, so no later pass meets it.
/// </summary>
public sealed record ErrorType : CkType
{
    public static readonly ErrorType Instance = new();

    private ErrorType()
    {
    }

    public override T Accept<T>(ICkTypeVisitor<T> visitor) => visitor.VisitError(this);

    protected override string Spelled(Func<CkType, string> part) => "an unknown type";
}
