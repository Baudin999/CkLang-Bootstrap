# The throwaway box the gate's compiler-tests leg runs in: the .NET runtime
# for the host-built ckc.dll, and GNU binutils for the `as` and `ld` that
# Toolchain runs. scripts/test.sh tags the image with this file's hash and
# builds it only when no image of that tag exists.
FROM mcr.microsoft.com/dotnet/runtime:10.0-alpine
RUN apk add --no-cache binutils
