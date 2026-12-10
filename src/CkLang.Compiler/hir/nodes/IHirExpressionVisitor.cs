namespace CkLang.Compiler.Hir.Nodes;

/// <summary>One method per expression node, so a new node is a compile error in every pass until it handles it.</summary>
public interface IHirExpressionVisitor<out T>
{
    T VisitInteger(HirInteger integer);

    T VisitMarked(HirMarked marked);

    T VisitFraction(HirFraction fraction);

    T VisitString(HirString literal);

    T VisitChar(HirChar literal);

    T VisitBool(HirBool literal);

    T VisitList(HirList list);

    T VisitRecord(HirRecord record);

    T VisitLambda(HirLambda lambda);

    T VisitIf(HirIf conditional);

    T VisitMatch(HirMatch match);

    T VisitName(HirName name);

    T VisitApply(HirApply apply);

    T VisitTypeTest(HirTypeTest test);

    T VisitCoercion(HirCoercion coercion);

    T VisitPath(HirPath path);

    T VisitCall(HirCall call);

    T VisitField(HirField field);

    T VisitMockMember(HirMockMember read);

    T VisitIndex(HirIndex index);

    T VisitCollect(HirCollect collect);

    T VisitAwait(HirAwait awaited);

    T VisitPipe(HirPipe pipe);

    T VisitPiped(HirPiped piped);
}
