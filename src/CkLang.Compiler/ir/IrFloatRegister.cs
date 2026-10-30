namespace CkLang.Compiler.Ir;

/// <summary>
/// The float registers an instruction of LIR names by itself: the eight that carry a call's float arguments, float i in
/// register i, the first of which carries a call's float result, and which the lowering into LIR uses as the scratch of
/// a float operation between calls. No slot lives in one, so no slot's value is held in one across a call.
/// </summary>
public enum IrFloatRegister
{
    Xmm0,
    Xmm1,
    Xmm2,
    Xmm3,
    Xmm4,
    Xmm5,
    Xmm6,
    Xmm7,
}
