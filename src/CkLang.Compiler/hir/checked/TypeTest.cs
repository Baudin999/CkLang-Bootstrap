using CkLang.Compiler.Hir.Nodes;
using CkLang.Compiler.Hir.Types;

namespace CkLang.Compiler.Hir.Checked;

/// <summary>
/// A test of a type parameter's type around a scope, which only a specialisation decides: an arm's or an `is` test's
/// pattern on a value of <paramref name="Parameter"/>, or the `where` of an arm, as `where T is Area`, which tests
/// <paramref name="Parameter"/> itself. <paramref name="Test"/> is the pattern or the `where`, whose narrower guard
/// <see cref="CheckedProgram.Admits"/> decides it. The scope runs in a specialisation where the test holds as
/// <paramref name="Holds"/> says. An arm runs where its pattern holds and no pattern before it does.
/// </summary>
public sealed record TypeTest(HirNode Test, TypeParameter Parameter, bool Holds);
