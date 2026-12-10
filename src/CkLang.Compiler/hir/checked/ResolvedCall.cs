using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// The function a call reaches, who answers it when the written callee does not say, and the value of each parameter
/// in order: a method on a value takes its receiver first. The first <see cref="Typed"/> values were typed to find the
/// function, so only the rest are fitted to their parameters. A generic function's call holds the type each of its
/// type parameters is pinned to in <see cref="Types"/>. A method a guard gives a type parameter, `t.area()`, is the
/// method of the trait in <see cref="Given"/>; it has no impl until a specialisation pins the type of its receiver, the
/// first argument, and then the one impl of the trait at that concrete type answers it. No table of methods is kept at
/// run time. A method found by its receiver holds the trait's declaration of it in <see cref="Declared"/>.
/// </summary>
public sealed record ResolvedCall(HirFn Function, Provided? Through, IReadOnlyList<HirExpression> Arguments, int Typed)
{
    public IReadOnlyList<CkType> Types { get; init; } = [];

    public HirTrait? Given { get; init; }

    /// <summary>
    /// The types a call writes for the trait it names, `Mailbox&lt;A, M&gt;::post(m)`, when they name its caller's own
    /// type parameters, or `Roster&lt;Listed&gt;::start()`, whose impl each program makes: the impl is the one at the
    /// concrete types each specialisation pins them to, found by them and not by a receiver. Null for any other call.
    /// </summary>
    public IReadOnlyList<CkType>? Keyed { get; init; }

    /// <summary>
    /// The effect of the operation a stdlib call names, which the stdlib's check resolves to the effect's declaration of
    /// it and each program's build wires to the provider its config chooses; null for any other call.
    /// </summary>
    public string? Wired { get; init; }

    /// <summary>The call a <see cref="Keyed"/> trait call is, where a specialisation that finds no impl is refused.</summary>
    public HirCall? At { get; init; }

    public (HirTrait Trait, HirFn Method)? Declared { get; init; }

    /// <summary>
    /// How the impl's method reads at the newtype that inherits it from its representation: each type of its signature
    /// at the call's types read at the newtype, and each value it pins by read at the representation;
    /// <see cref="Inheritance.None"/> for a function called as it is declared.
    /// </summary>
    public Inheritance Inherited { get; init; } = Inheritance.None;

    /// <summary>Whether the parameter at <paramref name="index"/> is mut, so the call lends it the place its value names.</summary>
    public bool Lends(int index) => Function.Signature.Parameters.Lends(index);

    /// <summary>The values the call lends, each one a mut parameter takes, in order.</summary>
    public IReadOnlyList<HirExpression> Lent => Function.Signature.Parameters.Lent(Arguments);

    /// <summary>
    /// Whether the parameter at <paramref name="index"/> is declared the trait's type parameter bare, which the receiver
    /// pinned: its value is exactly that type, never widened into it.
    /// </summary>
    public bool Pins(int index) =>
        (Given is { } given ? (given, Function) : Declared) is var (trait, method) && Bare(trait, method, index);

    /// <summary>
    /// Whether the parameter of <paramref name="method"/> at <paramref name="index"/> is declared the one type parameter
    /// of <paramref name="trait"/>, bare.
    /// </summary>
    public static bool Bare(HirTrait trait, HirFn method, int index) =>
        method.Signature.Parameters.Parameters.ElementAtOrDefault(index)?.Type is HirNamedType { Arguments: null } type
        && type.Name.Text == trait.Head.Generics!.Parameters[0].Name.Text;
}
