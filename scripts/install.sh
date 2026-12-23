#!/bin/sh
# gemini-dock Linux Installer (no root required)
# Usage (curl or wget):
#   curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
#   wget -qO- https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
# Optional version pin:
#   GEMINI_DOCK_VERSION=v0.1.0 curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh
# Optional allow unverified install if SHA256SUMS.txt is unavailable (not recommended):
#   GEMINI_DOCK_ALLOW_UNVERIFIED=1 curl -fsSL https://raw.githubusercontent.com/nohalf-lab/gemini-dock/main/scripts/install.sh | sh

set -eu

REPO="nohalf-lab/gemini-dock"
ASSET_NAME="gemini-dock-linux-x86_64"
ICON_ASSET="gemini-dock.png"
VERSION="${GEMINI_DOCK_VERSION:-latest}"
INSTALL_DIR="${HOME}/.local/bin"
TARGET_BIN="${INSTALL_DIR}/gemini-dock"

OS="$(uname -s)"
ARCH="$(uname -m)"

if [ "$OS" = "Darwin" ]; then
    printf 'No prebuilt macOS binary is available yet.\n' >&2
    printf 'Build from source on macOS with Rust (https://rustup.rs):\n' >&2
    printf '  git clone https://github.com/%s.git && cd gemini-dock && cargo build --release --bin gemini-dock\n' "$REPO" >&2
    exit 1
elif [ "$OS" != "Linux" ]; then
    printf 'Unsupported OS: %s. For Windows, use scripts/install.ps1.\n' "$OS" >&2
    exit 1
fi

if [ "$ARCH" != "x86_64" ] && [ "$ARCH" != "amd64" ]; then
    printf 'No prebuilt binary for architecture: %s. Build from source with: cargo build --release --bin gemini-dock\n' "$ARCH" >&2
    exit 1
fi

download_file() {
    url="$1"
    out="$2"
    if command -v curl >/dev/null 2>&1; then
        curl -fsSL "$url" -o "$out"
    elif command -v wget >/dev/null 2>&1; then
        wget -qO "$out" "$url"
    else
        printf 'Error: neither curl nor wget is installed.\n' >&2
        exit 1
    fi
}

resolve_latest_tag() {
    latest_url="https://github.com/${REPO}/releases/latest"
    loc=""
    if command -v curl >/dev/null 2>&1; then
        loc="$(curl -fsSLI "$latest_url" 2>/dev/null | awk '{
            sub(/\r$/, "");
            if (tolower($1) == "location:" && index($2, "/releases/tag/") > 0) {
                found = $2;
            }
        } END { print found }' || true)"
    elif command -v wget >/dev/null 2>&1; then
        loc="$(wget --max-redirect=0 -S -O /dev/null "$latest_url" 2>&1 | awk '{
            sub(/\r$/, "");
            if (tolower($1) == "location:" && index($2, "/releases/tag/") > 0) {
                print $2;
                exit;
            }
        }' || true)"
    fi
    case "$loc" in
        */releases/tag/*)
            tag="${loc##*/releases/tag/}"
            tag="${tag%%\?*}"
            tag="${tag%%#*}"
            printf '%s' "$tag"
            ;;
    esac
}

lookup_checksum() {
    target_name="$1"
    sums_file="$2"
    awk -v name="$target_name" '{
        sub(/\r$/, "");
        f = $2;
        sub(/^\*/, "", f);
        idx = index(f, "/" name);
        if (f == name || (idx > 0 && idx == length(f) - length(name))) {
            print tolower($1);
            exit;
        }
    }' "$sums_file"
}

compute_sha256() {
    file_path="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$file_path" | awk '{print tolower($1)}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$file_path" | awk '{print tolower($1)}'
    else
        printf ''
    fi
}

# Resolve /releases/latest redirect tag ONCE so binary, SHA256SUMS.txt, and icon come from the exact same release
if [ "$VERSION" = "latest" ]; then
    RESOLVED_TAG="$(resolve_latest_tag)"
    if [ -n "$RESOLVED_TAG" ]; then
        VERSION="$RESOLVED_TAG"
        BASE_URL="https://github.com/${REPO}/releases/download/${RESOLVED_TAG}"
    else
        BASE_URL="https://github.com/${REPO}/releases/latest/download"
    fi
else
    BASE_URL="https://github.com/${REPO}/releases/download/${VERSION}"
fi

BIN_URL="${BASE_URL}/${ASSET_NAME}"
SUMS_URL="${BASE_URL}/SHA256SUMS.txt"

TMP_DIR="$(mktemp -d)"
STAGE_BIN=""
trap 'rm -rf "$TMP_DIR"; [ -n "$STAGE_BIN" ] && rm -f "$STAGE_BIN"' EXIT INT TERM

TMP_BIN="${TMP_DIR}/${ASSET_NAME}"
TMP_SUMS="${TMP_DIR}/SHA256SUMS.txt"
TMP_ICON="${TMP_DIR}/${ICON_ASSET}"

printf 'Downloading %s (%s)...\n' "$ASSET_NAME" "$VERSION"
if ! download_file "$BIN_URL" "$TMP_BIN"; then
    printf 'Error: Could not download %s from %s.\n' "$ASSET_NAME" "$BIN_URL" >&2
    printf 'The GitHub Release may not be published yet (the v0.1.0 release is currently a draft), so no release asset exists.\n' >&2
    printf 'Build from source instead (Rust stable, see .github/workflows/ci.yml for Linux dev packages):\n' >&2
    printf '  git clone https://github.com/%s.git\n' "$REPO" >&2
    printf '  cd gemini-dock && cargo build --release --bin gemini-dock\n' >&2
    exit 1
fi

ALLOW_UNVERIFIED="${GEMINI_DOCK_ALLOW_UNVERIFIED:-0}"
SUMS_DOWNLOADED=0

# Verify SHA256 checksum (fail closed unless GEMINI_DOCK_ALLOW_UNVERIFIED=1)
if download_file "$SUMS_URL" "$TMP_SUMS" 2>/dev/null; then
    SUMS_DOWNLOADED=1
    EXPECTED="$(lookup_checksum "$ASSET_NAME" "$TMP_SUMS")"

    if [ -z "$EXPECTED" ]; then
        if [ "$ALLOW_UNVERIFIED" = "1" ]; then
            printf 'Warning: No entry for %s in SHA256SUMS.txt; continuing unverified because GEMINI_DOCK_ALLOW_UNVERIFIED=1 is set.\n' "$ASSET_NAME" >&2
        else
            printf 'Error: No checksum entry for %s found in SHA256SUMS.txt.\nRefusing to install an unverified binary (set GEMINI_DOCK_ALLOW_UNVERIFIED=1 to override).\n' "$ASSET_NAME" >&2
            exit 1
        fi
    else
        ACTUAL="$(compute_sha256 "$TMP_BIN")"

        if [ -z "$ACTUAL" ]; then
            if [ "$ALLOW_UNVERIFIED" = "1" ]; then
                printf 'Warning: sha256sum/shasum not found; continuing unverified because GEMINI_DOCK_ALLOW_UNVERIFIED=1 is set.\n' >&2
            else
                printf 'Error: Neither sha256sum nor shasum is installed; cannot verify checksum.\nRefusing to install an unverified binary (set GEMINI_DOCK_ALLOW_UNVERIFIED=1 to override).\n' >&2
                exit 1
            fi
        else
            if [ "$ACTUAL" != "$EXPECTED" ]; then
                printf 'Error: SHA256 checksum mismatch for %s!\n  Expected: %s\n  Actual:   %s\n' \
                    "$ASSET_NAME" "$EXPECTED" "$ACTUAL" >&2
                exit 1
            fi
            printf 'SHA256 verified: %s\n' "$ACTUAL"
        fi
    fi
else
    if [ "$ALLOW_UNVERIFIED" = "1" ]; then
        printf 'Warning: SHA256SUMS.txt could not be downloaded; continuing unverified because GEMINI_DOCK_ALLOW_UNVERIFIED=1 is set.\n' >&2
    else
        printf 'Error: Failed to download SHA256SUMS.txt from %s.\nRefusing to install an unverified binary (set GEMINI_DOCK_ALLOW_UNVERIFIED=1 to override).\n' "$SUMS_URL" >&2
        exit 1
    fi
fi

mkdir -p "$INSTALL_DIR"
# Stage on the target filesystem first so mv is an atomic rename (avoids ETXTBSY if running)
STAGE_BIN="${TARGET_BIN}.tmp.$$"
cp "$TMP_BIN" "$STAGE_BIN"
chmod 0755 "$STAGE_BIN"
mv -f "$STAGE_BIN" "$TARGET_BIN"
STAGE_BIN=""

DATA_HOME="${XDG_DATA_HOME:-${HOME}/.local/share}"
ICON_DIR="${DATA_HOME}/icons/hicolor/256x256/apps"
ICON_FILE="${ICON_DIR}/gemini-dock.png"
ICON_URL="${BASE_URL}/${ICON_ASSET}"
ICON_INSTALLED=""
if mkdir -p "$ICON_DIR" 2>/dev/null; then
    if download_file "$ICON_URL" "$TMP_ICON" 2>/dev/null; then
        ICON_OK=1
        if [ "$SUMS_DOWNLOADED" = "1" ]; then
            EXPECTED_ICON="$(lookup_checksum "$ICON_ASSET" "$TMP_SUMS")"
            if [ -z "$EXPECTED_ICON" ]; then
                # Fail closed: SHA256SUMS.txt was downloaded but has no entry for the icon.
                printf 'Warning: SHA256SUMS.txt has no checksum entry for %s; skipping icon install.\n' "$ICON_ASSET" >&2
                ICON_OK=0
            else
                ACTUAL_ICON="$(compute_sha256 "$TMP_ICON")"
                if [ -z "$ACTUAL_ICON" ] || [ "$ACTUAL_ICON" != "$EXPECTED_ICON" ]; then
                    printf 'Warning: SHA256 checksum mismatch for %s; skipping icon install.\n' "$ICON_ASSET" >&2
                    ICON_OK=0
                fi
            fi
        fi
        if [ "$ICON_OK" = "1" ]; then
            cp "$TMP_ICON" "$ICON_FILE" 2>/dev/null || ICON_OK=0
            if [ "$ICON_OK" = "1" ]; then
                chmod 0644 "$ICON_FILE" 2>/dev/null || true
                ICON_INSTALLED="$ICON_FILE"
                if command -v gtk-update-icon-cache >/dev/null 2>&1; then
                    gtk-update-icon-cache -f -t "${DATA_HOME}/icons/hicolor" >/dev/null 2>&1 || true
                fi
            else
                rm -f "$ICON_FILE" 2>/dev/null || true
            fi
        fi
    fi
fi

DESKTOP_DIR="${DATA_HOME}/applications"
DESKTOP_FILE="${DESKTOP_DIR}/gemini-dock.desktop"
DESKTOP_INSTALLED=""
if mkdir -p "$DESKTOP_DIR" 2>/dev/null; then
    if cat > "$DESKTOP_FILE" <<EOF
[Desktop Entry]
Type=Application
Name=gemini-dock
Comment=Lightweight pure-Rust AI sidebar for Gemini Web, Gemini API, Antigravity & Local LLMs
Exec="${TARGET_BIN}"
Icon=gemini-dock
StartupWMClass=gemini-dock
Terminal=false
Categories=Development;Utility;
StartupNotify=false
EOF
    then
        DESKTOP_INSTALLED="$DESKTOP_FILE"
        if command -v update-desktop-database >/dev/null 2>&1; then
            update-desktop-database "$DESKTOP_DIR" >/dev/null 2>&1 || true
        fi
        if command -v kbuildsycoca6 >/dev/null 2>&1; then
            kbuildsycoca6 >/dev/null 2>&1 || true
        elif command -v kbuildsycoca5 >/dev/null 2>&1; then
            kbuildsycoca5 >/dev/null 2>&1 || true
        fi
    fi
fi

printf '\nInstalled gemini-dock to %s\n' "$TARGET_BIN"
if [ -n "$ICON_INSTALLED" ]; then
    printf 'App icon:      %s\n' "$ICON_INSTALLED"
fi
if [ -n "$DESKTOP_INSTALLED" ]; then
    printf 'Desktop entry: %s\n' "$DESKTOP_INSTALLED"
fi

# Non-fatal post-install preflight: shared libs / glibc floor and GUI display session
if command -v ldd >/dev/null 2>&1; then
    MISSING_LIBS="$(ldd "$TARGET_BIN" 2>&1 | grep -E 'not found|GLIBC_' || true)"
    if [ -n "$MISSING_LIBS" ]; then
        printf '\nWarning: Missing Linux runtime libraries or incompatible glibc detected:\n%s\n' "$MISSING_LIBS" >&2
        printf '  Ubuntu/Debian: sudo apt-get install -y libxkbcommon0 libwayland-client0 libx11-6 libxcb1 libgl1 libegl1 zenity\n' >&2
        printf '  Fedora:        sudo dnf install -y libxkbcommon wayland-client libX11 libxcb mesa-libGL mesa-libEGL zenity\n' >&2
        printf '  Arch Linux:    sudo pacman -S --needed libxkbcommon wayland libx11 libxcb libglvnd zenity\n' >&2
        printf '  If glibc < 2.35 (e.g. Ubuntu 20.04 / Debian 11), build from source: cargo build --release --bin gemini-dock\n' >&2
    fi
fi

if [ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]; then
    printf '\nNote: No active GUI display detected ($DISPLAY and $WAYLAND_DISPLAY are unset).\n'
    printf '  Launch gemini-dock from your desktop session, or on WSL2 ensure WSLg is enabled.\n'
fi

IN_PATH=0
case ":${PATH}:" in
    *":${INSTALL_DIR}:"*)
        IN_PATH=1
        ;;
esac

if [ "$IN_PATH" -eq 0 ]; then
    USER_SHELL="$(basename "${SHELL:-sh}")"
    printf '\n%s is not in your current PATH.\n' "$INSTALL_DIR"
    case "$USER_SHELL" in
        fish)
            printf '  Add permanently (fish): fish_add_path ~/.local/bin\n'
            ;;
        zsh)
            printf '  Add permanently (zsh):  echo '\''export PATH="$HOME/.local/bin:$PATH"'\'' >> ~/.zshrc && . ~/.zshrc\n'
            ;;
        bash)
            printf '  Add permanently (bash): echo '\''export PATH="$HOME/.local/bin:$PATH"'\'' >> ~/.bashrc && . ~/.bashrc\n'
            ;;
        *)
            printf '  Add permanently:        echo '\''export PATH="$HOME/.local/bin:$PATH"'\'' >> ~/.profile\n'
            ;;
    esac
    printf '  Or run immediately:     %s\n' "$TARGET_BIN"
    LAUNCH_HINT="$TARGET_BIN"
else
    LAUNCH_HINT="gemini-dock"
fi

printf '\nQuick start: launch '\''%s'\'' -> works immediately with Gemini Web (no API key or Node.js required; Alt+Shift+Space anytime, compositor-dependent on Wayland).\n' "$LAUNCH_HINT"
printf 'Power users: switch to Direct Mode anytime for GEMINI_API_KEY (https://aistudio.google.com/apikey), Ollama/LM Studio, or Antigravity (agy).\n'
