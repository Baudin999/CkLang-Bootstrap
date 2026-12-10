namespace CkLang.Compiler.Foundation;

/// <summary>
/// A place in the source, opaque: place i is the <c>i</c>th place the <see cref="SourceMap"/> of the run holds, from 1,
/// and place -i the <c>i</c>th place a layer over it holds. Every AST, HIR, MIR and LIR node carries one, handed on at
/// each lowering, and a diagnostic names its place by one, so no later layer needs an AST type to point at the source.
/// The <see cref="ErrorSink"/> resolves it to its file, its span and the text written there.
/// </summary>
public readonly record struct SourceId(int Index);
