using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Proofs;

/// <summary>
/// How the call at <see cref="Call"/> in <see cref="Function"/> meets <see cref="Requirement"/> of its callee, by
/// <see cref="Value"/>, what is known of the required value with the arguments it passes.
/// </summary>
public sealed record Meeting(string Function, SourceId Call, Requirement Requirement, KnownInteger Value, Meets Meets);

/// <summary>How a call meets a requirement of its callee.</summary>
public enum Meets
{
    /// <summary>The facts at the call prove it.</summary>
    Proven,

    /// <summary>Its function's callers prove it: its arguments come from its own parameters.</summary>
    PassedOn,

    /// <summary>It is not proven, and it cannot be passed on: the claim's check runs, and the call is reported.</summary>
    Unmet,

    /// <summary>The call fails it whenever it runs, on the value <see cref="Meeting.Value"/> holds: the call is refused.</summary>
    Fails,
}
