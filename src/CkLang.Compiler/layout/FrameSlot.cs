namespace CkLang.Compiler.Layout;

/// <summary>
/// Where a slot of a function lies. A named slot and a temporary lie in the function's frame, the names first. A passed
/// slot is a parameter its caller writes into its own outgoing area, where the function reads it, so it takes no byte
/// of the function's frame.
/// </summary>
public enum FrameSlot
{
    Named,
    Temporary,
    Passed,
}
