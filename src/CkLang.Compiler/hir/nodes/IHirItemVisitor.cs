namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per item node, so a new node is a compile error in every pass until it handles it.</summary>
public interface IHirItemVisitor<out T>
{
    T VisitFn(HirFn fn);

    T VisitConst(HirConst constant);

    T VisitRecordDecl(HirRecordDecl record);

    T VisitData(HirData data);

    T VisitEffect(HirEffect effect);

    T VisitTrait(HirTrait trait);

    T VisitImpl(HirImpl impl);

    T VisitMock(HirMock mock);

    T VisitState(HirState state);

    T VisitLeaf(HirLeaf leaf);

    T VisitAlias(HirAlias alias);

    T VisitNewtype(HirNewtype newtype);

    T VisitDistinct(HirDistinct distinct);

    T VisitOperator(HirOperatorDecl declaration);

    T VisitConfig(HirConfig config);
}
