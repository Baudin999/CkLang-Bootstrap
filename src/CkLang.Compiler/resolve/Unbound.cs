using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Resolve;

/// <summary>
/// The refusal of a name bound to nothing, written once. The resolver refuses a name the scope binds nothing; the
/// checker refuses one the resolver left open that closes on nothing: a variant's name no variant of its place is, or a
/// word glued to digits no claim owns.
/// </summary>
public static class Unbound
{
    public const string Help = "Bind it with `let` before this use.";

    public const string Code = ErrorCodes.UnboundName;

    public static string Message(string name) => $"`{name}` is not bound here";
}
