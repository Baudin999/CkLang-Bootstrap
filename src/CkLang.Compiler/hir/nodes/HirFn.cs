using CkLang.Compiler.Hir.Checked;
using CkLang.Compiler.Hir.Symbols;
using CkLang.Compiler.Hir.Types;
using CkLang.Compiler.Lexer;

namespace CkLang.Compiler.Hir.Nodes;

/// <summary>
/// A function: whether it is a test, its name, the bound of its recursion when it calls itself, its signature, and its
/// body, or none for a Floor leaf or a method a trait declares. A test is a root entry of a run of its own, as `main`
/// is of the program: no call reaches it. A function of a provider of several effects names the effect whose operation
/// it answers, `fn File::remove`, and its module knows it by both names, <see cref="Key"/>.
/// </summary>
public sealed class HirFn(HirSpan span, bool test, Token name, HirExpression? rec, HirSignature signature, HirBlock? body) : HirItem(span)
{
    /// <summary>Whether it is written `test fn`, a test `ckc test` runs.</summary>
    public bool Test { get; } = test;

    public Token Name { get; } = name;

    /// <summary>
    /// The name its source writes, when the desugaring names it otherwise: `get`, a web actor's verb, which is the method
    /// `receive` of its trait. Null when its source writes <see cref="Name"/>.
    /// </summary>
    public Token? Written { get; init; }

    /// <summary>The name a diagnostic calls it by: the one its source writes.</summary>
    public string Called => (Written ?? Name).Text;

    /// <summary>`File` of `fn File::remove`, the effect whose operation it answers, or null when its name stands alone.</summary>
    public Token? Answers { get; init; }

    /// <summary>The effect <see cref="Answers"/> names, or null when it names none. The resolver writes it.</summary>
    public Slot<Symbol?> Answered { get; } = new(HirPass.Resolve, empty: null);

    /// <summary>The name its module knows it by: its name, after the effect it answers when it names one, as `File::remove`.</summary>
    public string Key => Answers is { } effect ? Syntax.Path(effect.Text, Name.Text) : Name.Text;

    /// <summary>
    /// The literal of the Linux syscall it makes, `N` of `fn leaf { syscall: N } (…)`, for a Floor leaf of the kernel;
    /// null for any other function. The checker reads its number.
    /// </summary>
    public Token? Syscall { get; init; }

    /// <summary>The leaf of the kernel it is, as the checker proved its declaration, or null for any other function or a leaf it refused. The checker writes it.</summary>
    public Slot<KernelLeaf?> Kernel { get; } = new(HirPass.Check, empty: null);

    /// <summary>The N of `rec&lt;N&gt;`, a literal or a constant's name, or null for a function that declares no recursion.</summary>
    public HirExpression? Rec { get; } = rec;

    /// <summary>The most levels it recurses, read once from <see cref="Rec"/>, or null without one. The checker writes it.</summary>
    public Slot<Int128?> Levels { get; } = new(HirPass.Check, empty: null);

    public HirSignature Signature { get; } = signature;

    /// <summary>Where its frame waits when a call of it stops at an `await`, an actor's receive's slot, or null for a function that never stops.</summary>
    public HirHome? Home { get; init; }

    /// <summary>Its body; `= value` is a block of its tail alone.</summary>
    public HirBlock? Body { get; } = body;

    /// <summary>What it declares: a function of its module, an operation of its effect, a method of its trait, or a method of its impl. The resolver writes it.</summary>
    public Slot<OwnerSymbol> Declares { get; } = new(HirPass.Resolve);

    /// <summary>
    /// The type parameters its parameters' types declare, in the order they are written: each value parameter they bind
    /// where they first name it, as `n` of `fn greet(name: String&lt;size: n&gt;)`, of the type of the part it gives, so
    /// its `&lt;…&gt;` need not declare it, and the type parameter a parameter's type that names a trait stands for, as
    /// `Foo` of `fn getBar(f: Foo&lt;bar: b&gt;)`, guarded by the trait. The resolver writes them; none when they declare none.
    /// </summary>
    public Slot<IReadOnlyList<HirTypeParameter>> Bound { get; } = new(HirPass.Resolve, []);

    /// <summary>
    /// The type parameters it takes: first its impl's, owned by the impl, or its trait's, owned by it, then its own, owned
    /// by it, those its `&lt;…&gt;` declares and then those its parameters' types bind, each at its place in this list. The checker writes it once, so its signature and its body name the same
    /// type parameters; a tree it refused, or does not read, holds null: a Floor leaf, whose types are read where it is
    /// applied.
    /// </summary>
    public Slot<IReadOnlyList<TypeParameter>?> Generics { get; } = Slot<IReadOnlyList<TypeParameter>?>.Abandonable(HirPass.Check, null);

    /// <summary>
    /// Each field of a trait its parameters' types read, as `bar: b` of `f: Foo&lt;bar: b&gt;`, in the order they are
    /// written: each call pins what the part names to the value the impl at the type it passes fixes. The checker writes
    /// them with its signature; a tree it refused, or does not read, holds none.
    /// </summary>
    public Slot<IReadOnlyList<FieldRead>> Reads { get; } = Slot<IReadOnlyList<FieldRead>>.Abandonable(HirPass.Check, []);

    /// <summary>What owns the type parameters it takes: itself, and the impl of a method of an impl, whose type parameters it takes first.</summary>
    public IReadOnlyList<HirNode> TypeOwners => Declares.Value is ImplMethodSymbol { Impl: var impl } ? [this, impl] : [this];

    protected override HirNode?[] Parts() => [Rec, Signature, Body];

    public override IEnumerable<(Token Name, Symbol Symbol)> Names()
    {
        var names = new List<(Token Name, Symbol Symbol)>();
        if (Answers is { } effect && Answered.Value is { } answered)
        {
            names.Add((effect, answered));
        }

        names.Add((Name, Declares.Value));
        return names;
    }

    protected override IHirSlot[] Slots() => [Declares, Answered, Bound, Generics, Reads, Levels, Kernel];

    public override T Accept<T>(IHirItemVisitor<T> visitor) => visitor.VisitFn(this);
}
