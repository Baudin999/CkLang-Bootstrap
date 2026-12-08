namespace CkLang.Compiler.Mir;

/// <summary>
/// The local <see cref="Local"/>, a value stored in bytes, starts a new value here, which what follows writes, whole or
/// part by part, before it reads it: nothing it held before is read after this. It writes nothing, and only the
/// liveness of the local reads it, where a stop keeps only what the call reads after it goes on.
/// </summary>
public sealed record MirFresh(MirLocal Local) : MirStatement
{
    public override T Accept<T>(IMirStatementVisitor<T> visitor) => visitor.VisitFresh(this);
}
