using CkLang.Compiler.Foundation;

namespace CkLang.Compiler.Parser.Ast;

/// <summary>What a newtype after its representation says it inherits: <see cref="DeriveEvery"/> or <see cref="DeriveTraits"/>.</summary>
public abstract class DeriveClause(SourceText file) : Node(file);
