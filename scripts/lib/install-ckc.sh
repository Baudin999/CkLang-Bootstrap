# shellcheck shell=bash
# Shared by deploy-local.sh and deploy-local-aot.sh: where ckc is installed, how
# the old Rust compiler is removed and what the launcher says. Sourced, never run.
# The two scripts install to the same place, so the last one run wins.

libexec="$HOME/.local/libexec"
launcher="$HOME/.local/bin/ckc"

# Deletes everything of the old Rust compiler. The old install left the binary,
# the launcher, the crt object and the runtime staticlib. The C# compiler ships
# its own ck_start.s inside ckc-cs.
remove_old_compiler() {
    rm -f "$libexec/ckc" "$libexec/ck_start.o" "$libexec/libck_rt.a" "$launcher"
}

# write_launcher <install_dir> <repo_root>
# The C# CLI requires --stdlib, so the launcher adds the repo's stdlib unless the
# caller names one. The repo path is baked in.
write_launcher() {
    local install_dir="$1" root="$2"
    mkdir -p "$(dirname "$launcher")"
    cat >"$launcher" <<LAUNCHER
#!/usr/bin/env bash
for arg in "\$@"; do
    [[ "\$arg" == --stdlib ]] && exec "$install_dir/ckc" "\$@"
done
exec "$install_dir/ckc" "\$@" --stdlib "$root/tests/stdlib"
LAUNCHER
    chmod +x "$launcher"
}
