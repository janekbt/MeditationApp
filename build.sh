#!/usr/bin/env bash
# build.sh — hands-off build-from-source for both shells.
#
#   ./build.sh gtk                # GTK app, release build
#   ./build.sh android            # optimized APK (signed with your
#                                 # own release key if configured,
#                                 # else the debug keystore)
#   ./build.sh {gtk|android} --debug   # faster build for hacking
#
# What "hands-off" means here: dependency installation for
# Debian/Ubuntu, Fedora and Arch (sudo will prompt once), version
# floors checked BEFORE the long compile, known pitfalls handled:
#   * GTK/libadwaita floor (4.18 / 1.7) — checked up front with a
#     clear message + the Flatpak fallback, instead of a mid-build
#     pkg-config error.
#   * blueprint-compiler >= 0.16 required (Debian bookworm's is
#     too old — the message says what to do).
#   * Rust via rustup preferred; the Android target install needs
#     rustup, and distro rustc that is too old fails cargo's
#     edition check mid-build otherwise.
#   * Low-RAM guard: heavy LTO link steps have frozen a 16 GiB
#     machine before — parallelism is capped when RAM is tight.
#   * Android toolchain (SDK/NDK/Gradle) is bootstrapped by
#     build-aux/setup-android.sh (idempotent, pinned versions, and a
#     pinned JDK 17 when none is installed: the reproducible-build
#     dexer pin rejects newer); this script installs what that needs
#     (a C compiler, unzip, curl).
set -euo pipefail
cd "$(dirname "$0")"

log()  { printf '\033[1;32m[build]\033[0m %s\n' "$*"; }
die()  { printf '\033[1;31m[build]\033[0m %s\n' "$*" >&2; exit 1; }

TARGET="${1:-}"; shift || true
MODE=release
MCP=0
for a in "$@"; do case "$a" in
    --debug) MODE=debug ;;
    --release) MODE=release ;;
    --mcp) MCP=1 ;;
    *) die "unknown flag: $a" ;;
esac; done
[[ "$TARGET" == gtk || "$TARGET" == android ]] \
    || die "usage: ./build.sh {gtk|android} [--debug|--release] [--mcp]"
# Slint's MCP server can read and drive the whole app, sync settings
# included, so it only goes into emulator debug builds (BUILDING.md).
[[ "$MCP" == 0 || ( "$TARGET" == android && "$MODE" == debug ) ]] \
    || die "--mcp needs: ./build.sh android --debug --mcp"

# ── Distro detection ─────────────────────────────────────────────────
PM=""
if command -v apt-get >/dev/null; then PM=apt
elif command -v dnf >/dev/null;   then PM=dnf
elif command -v pacman >/dev/null; then PM=pacman
fi

install_pkgs() {
    # $@ = packages in the current PM's naming. No-op if PM unknown
    # (caller printed the manual list already).
    case "$PM" in
        apt)    sudo apt-get update -qq
                sudo env DEBIAN_FRONTEND=noninteractive \
                    apt-get install -y --no-install-recommends "$@" ;;
        dnf)    sudo dnf install -y "$@" ;;
        pacman) sudo pacman -S --needed --noconfirm "$@" ;;
    esac
}

# ── Shared: Rust ─────────────────────────────────────────────────────
ensure_rust() {
    # Where the installer below puts it (--no-modify-path), maybe on an
    # earlier run.
    export PATH="$HOME/.cargo/bin:$PATH"
    if command -v rustup >/dev/null; then
        return
    fi
    if command -v cargo >/dev/null && [[ "$TARGET" == gtk ]]; then
        # Distro cargo can build the GTK shell if new enough
        # (rust-toolchain.toml is a rustup concept; plain cargo
        # ignores it). The floor is the workspace rust-version.
        local v floor; v=$(rustc --version | grep -oP '1\.\K[0-9]+')
        floor=$(grep -oP '^rust-version = "1\.\K[0-9]+' Cargo.toml)
        (( v >= floor )) || die "rustc 1.$v is too old — install rustup: https://rustup.rs"
        log "using distro rust ($(rustc --version)) — fine for the GTK build"
        return
    fi
    command -v curl >/dev/null || install_pkgs curl ca-certificates
    log "installing rustup (official installer, ~/.cargo) …"
    # No default toolchain: rust-toolchain.toml brings the pinned one.
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
        | sh -s -- -y --no-modify-path --default-toolchain none
}

# ── Shared: RAM guard ────────────────────────────────────────────────
ram_guard() {
    local kb; kb=$(grep MemTotal /proc/meminfo | grep -oP '[0-9]+')
    if (( kb < 20000000 )); then
        export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
        log "RAM < 20 GiB — capping cargo at ${CARGO_BUILD_JOBS} jobs (heavy LTO links have frozen smaller machines)"
    fi
}

# ═════════════════════════════════════ GTK ═══════════════════════════
build_gtk() {
    log "target: GTK shell ($MODE)"
    # Skip the package step entirely when everything is already
    # there — repeat builds shouldn't need sudo at all.
    if pkg-config --exists gtk4 libadwaita-1 gstreamer-1.0 2>/dev/null \
        && command -v meson >/dev/null && command -v ninja >/dev/null \
        && command -v blueprint-compiler >/dev/null \
        && command -v msgfmt >/dev/null; then
        log "system dependencies present — skipping package installation"
    else
    case "$PM" in
        apt)    install_pkgs build-essential meson ninja-build pkg-config \
                    libgtk-4-dev libadwaita-1-dev libgstreamer1.0-dev \
                    libgstreamer-plugins-base1.0-dev blueprint-compiler \
                    desktop-file-utils gettext ;;
        dnf)    install_pkgs gcc meson ninja-build pkgconf-pkg-config \
                    gtk4-devel libadwaita-devel gstreamer1-devel \
                    gstreamer1-plugins-base-devel blueprint-compiler \
                    desktop-file-utils gettext ;;
        pacman) install_pkgs base-devel meson ninja pkgconf gtk4 \
                    libadwaita gstreamer gst-plugins-base \
                    blueprint-compiler desktop-file-utils gettext ;;
        *)  log "unknown package manager — make sure these exist:"
            log "  meson ninja pkg-config gtk4>=4.18 libadwaita>=1.7 gstreamer blueprint-compiler>=0.16 gettext rust" ;;
    esac
    fi

    # Fail-early floors (the #1 support question: distro GTK too old).
    pkg-config --atleast-version=4.18 gtk4 \
        || die "gtk4 $(pkg-config --modversion gtk4 2>/dev/null || echo '?') is below the 4.18 floor.
Your distro is too old for a native build — use the Flatpak path instead:
  flatpak-builder --user --install --force-clean --install-deps-from=flathub \\
      flatpak_app build-aux/io.github.janekbt.Meditate.json"
    pkg-config --atleast-version=1.7 libadwaita-1 \
        || die "libadwaita $(pkg-config --modversion libadwaita-1 2>/dev/null || echo '?') is below the 1.7 floor — see the Flatpak fallback above."
    bp=$(blueprint-compiler --version 2>/dev/null | grep -oP '[0-9]+\.[0-9]+' | head -1 || echo 0)
    awk "BEGIN{exit !($bp >= 0.16)}" \
        || die "blueprint-compiler $bp is below 0.16 — install a newer one (pipx install blueprint-compiler works too)."

    ensure_rust
    ram_guard

    local bt=release; [[ "$MODE" == debug ]] && bt=debug
    ( cd meditate-gtk
      if [[ ! -d builddir ]]; then
          meson setup builddir --buildtype="$bt"
      else
          meson configure builddir --buildtype="$bt" >/dev/null
      fi
      ninja -C builddir )
    log "done → meditate-gtk/builddir/src/meditate"
    log "run it:            ./meditate-gtk/builddir/src/meditate"
    log "install system-wide: sudo ninja -C meditate-gtk/builddir install"
}

# ═══════════════════════════════════ Android ═════════════════════════
build_android() {
    log "target: Android APK ($MODE)"
    # The Rust build scripts link with the host's cc; setup-android.sh
    # needs unzip and curl and downloads everything else (JDK 17, SDK,
    # NDK r30) with pinned versions, idempotently; the Gradle wrapper
    # fetches Gradle.
    if ! { command -v cc && command -v unzip && command -v curl; } >/dev/null; then
        case "$PM" in
            apt)    install_pkgs build-essential unzip curl ca-certificates ;;
            dnf)    install_pkgs gcc unzip curl tar ;;
            pacman) install_pkgs base-devel unzip curl ;;
            *)      die "install a C compiler, unzip and curl, then rerun." ;;
        esac
    fi
    # Rust first: the bootstrap adds the Android targets to it.
    ensure_rust
    command -v rustup >/dev/null \
        || die "the Android target needs rustup (distro cargo can't add cross targets) — https://rustup.rs"
    ENV_SH="$HOME/.config/meditate-android/env.sh"
    # env.sh carries a hash of the pins that wrote it: any changed pin
    # sets up again.
    local pins
    pins="# pins: $(grep '^PINNED_' build-aux/setup-android.sh | sha256sum | cut -c1-16)"
    if [[ -r "$ENV_SH" ]] && grep -qxF "$pins" "$ENV_SH" && . "$ENV_SH" 2>/dev/null \
        && [[ -d "${ANDROID_NDK_ROOT:-/nonexistent}" ]]; then
        log "Android toolchain present (env.sh) — skipping bootstrap"
    else
        log "bootstrapping the Android toolchain and JDK 17 (one-time, ~3 GiB download) …"
        # No terminal on stdin, so it doesn't stop for "Press Enter".
        build-aux/setup-android.sh </dev/null
        . "$ENV_SH"
    fi
    rustup target add aarch64-linux-android >/dev/null
    ram_guard

    if [[ "$MCP" == 1 ]]; then
        # x86_64 only, so the APK can't be installed on an arm64 phone.
        rustup target add x86_64-linux-android >/dev/null
        export ABIS=x86_64 MEDITATE_CARGO_FEATURES=slint/mcp \
            MEDITATE_MCP_PORT=9315 SLINT_EMIT_DEBUG_INFO=1
        # slint/mcp needs crates the committed Cargo.lock doesn't list;
        # the build adds them, and the lock is put back afterwards.
        # The MCP library is removed from jniLibs as well: a later Gradle
        # build that doesn't go through build.sh (RELEASE.md) would
        # package it.
        LOCK_BACKUP="$(mktemp)"
        cp Cargo.lock "$LOCK_BACKUP"
        trap 'cp -f "$LOCK_BACKUP" Cargo.lock; rm -f "$LOCK_BACKUP";
              rm -rf meditate-android/android/app/src/main/jniLibs' EXIT
        log "MCP: x86_64 emulator build, server on 127.0.0.1:9315 (BUILDING.md)"
    fi

    local task=assembleDebug apk=debug/app-debug.apk
    [[ "$MODE" == release ]] && { task=assembleRelease; apk=release/app-release.apk; }
    ( cd meditate-android/android && ./gradlew ":app:${task}" )
    local out="meditate-android/android/app/build/outputs/apk/${apk}"
    [[ -f "$out" ]] || die "gradle reported success but ${out} is missing"
    log "done → ${out}"
    log "install: adb install -r ${out}"
    if [[ "$MODE" == release ]]; then
        if [[ -f "${MEDITATE_SIGNING:-$HOME/.config/meditate-android/signing.properties}" ]]; then
            log "note: signed with the release key from signing.properties"
        else
            log "note: no signing.properties — signed with the debug keystore (fine for sideloading)"
        fi
    fi
}

case "$TARGET" in
    gtk)     build_gtk ;;
    android) build_android ;;
esac
