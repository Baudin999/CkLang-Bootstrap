using CkLang.Compiler.Hir.Nodes;

namespace CkLang.Compiler.Checker;

/// <summary>
/// What the check of the stdlib settled, once, for every project: its program, with the roster of its impls, its call
/// graph and its known values; the unit <see cref="Types"/>, which declares the types every program needs; its
/// constants and the resolver that made its records and data types; and each tree a step of it refused. A project's
/// check extends each, so the stdlib's stays as it is however many projects read it.
/// </summary>
public sealed record CheckedStdlib(CheckedProgram Program, HirFile Types, Constants Constants, TypeResolver Resolver, IReadOnlySet<HirNode> Abandoned);
