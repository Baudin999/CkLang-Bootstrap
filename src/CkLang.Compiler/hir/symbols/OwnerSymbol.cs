namespace CkLang.Compiler.Hir.Symbols;

/// <summary>
/// A declaration whose written code declares locals, which lowering names each of them by: a function, an operation, a
/// trait's or an impl's method and an operator, whose signatures declare parameters and whose bodies declare the rest;
/// and a constant, whose value may hold a lambda, a match or a loop. A lambda is owned by the declaration it is written
/// in, never by itself, as its locals are.
/// </summary>
public abstract class OwnerSymbol : Symbol
{
    private protected OwnerSymbol()
    {
    }
}
