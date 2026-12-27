#!/usr/bin/env bash
#
# Build the Windows twinvq DLL, stage a ready-to-use package, and create a zip.
#
# Examples:
#   ./capi/build-dll.sh
#   ./capi/build-dll.sh --debug
#   ./capi/build-dll.sh --target i686-pc-windows-gnu
#   ./capi/build-dll.sh --no-zip --out-dir /tmp/twinvq-dist
#
set -euo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ROOT_DIR="$(cd -- "$SCRIPT_DIR/.." && pwd)"
cd "$ROOT_DIR"

TARGET="x86_64-pc-windows-gnu"
PROFILE="release"
PROFILE_DIR="release"
OUT_DIR="$ROOT_DIR/dist"
DO_ZIP=1
DO_SOURCE=1
DO_DEMO=1
CC_OVERRIDE=""

usage() {
    cat <<'EOF'
Usage: capi/build-dll.sh [options]

Options:
  --target <triple>   Windows target (default: x86_64-pc-windows-gnu)
  --debug             Build the debug profile
  --release           Build the release profile (default)
  --out-dir <dir>     Staging/zip directory (default: <repo>/dist)
  --cc <compiler>     C compiler used for the demo (default: auto-detect MinGW)
  --skip-demo         Do not compile examples/twinvq_demo.c
  --no-zip            Only stage the package, do not create a zip
  --no-source         Do not include the source tarball in the package
  -h, --help          Show this help

The package contains:
  bin/twinvq.dll, bin/twinvq_demo.exe (when available)
  lib/libtwinvq.dll.a (or the import library produced by the target)
  lib/pkgconfig/twinvq.pc
  include/twinvq.h
  examples/twinvq_demo.c
  source/twinvq-<version>-src.tar.gz (unless --no-source)
  LICENSE, README.md, VERSION.txt
EOF
}

while (($#)); do
    case "$1" in
        --target)
            TARGET="${2:?missing value for --target}"
            shift 2
            ;;
        --debug)
            PROFILE="debug"
            PROFILE_DIR="debug"
            shift
            ;;
        --release)
            PROFILE="release"
            PROFILE_DIR="release"
            shift
            ;;
        --out-dir)
            OUT_DIR="${2:?missing value for --out-dir}"
            shift 2
            ;;
        --cc)
            CC_OVERRIDE="${2:?missing value for --cc}"
            shift 2
            ;;
        --skip-demo)
            DO_DEMO=0
            shift
            ;;
        --no-zip)
            DO_ZIP=0
            shift
            ;;
        --no-source)
            DO_SOURCE=0
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "error: unknown option: $1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

case "$TARGET" in
    *windows*)
        ;;
    *)
        echo "error: this script packages Windows targets only (got $TARGET)" >&2
        exit 2
        ;;
esac

if ! command -v cargo >/dev/null 2>&1; then
    echo "error: cargo is not available" >&2
    exit 1
fi

if command -v rustup >/dev/null 2>&1; then
    if ! rustup target list --installed | grep -qx "$TARGET"; then
        echo "error: Rust target $TARGET is not installed." >&2
        echo "       Run: rustup target add $TARGET" >&2
        exit 1
    fi
fi

VERSION="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n1)"
if [ -z "$VERSION" ]; then
    echo "error: could not read the package version from Cargo.toml" >&2
    exit 1
fi

CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT_DIR/target}"
TARGET_DIR="$CARGO_TARGET_DIR/$TARGET/$PROFILE_DIR"

echo "Building twinvq-capi $VERSION for $TARGET ($PROFILE)..."

CARGO_ARGS=(build -p twinvq-capi --target "$TARGET")
if [ "$PROFILE" = "release" ]; then
    CARGO_ARGS+=(--release)
fi
cargo "${CARGO_ARGS[@]}"

DLL="$TARGET_DIR/twinvq.dll"
if [ ! -f "$DLL" ]; then
    echo "error: $DLL was not produced" >&2
    ls -la "$TARGET_DIR" >&2 || true
    exit 1
fi

IMPLIB=""
for candidate in \
    "$TARGET_DIR/libtwinvq.dll.a" \
    "$TARGET_DIR/twinvq.dll.a" \
    "$TARGET_DIR/twinvq.dll.lib" \
    "$TARGET_DIR/twinvq.lib"
do
    if [ -f "$candidate" ]; then
        IMPLIB="$candidate"
        break
    fi
done

if [ -z "$IMPLIB" ]; then
    echo "error: no import library found in $TARGET_DIR" >&2
    ls -la "$TARGET_DIR" >&2 || true
    exit 1
fi

PKG_NAME="twinvq-${VERSION}-${TARGET}"
STAGE="$OUT_DIR/$PKG_NAME"
rm -rf "$STAGE"
mkdir -p "$STAGE/bin" "$STAGE/lib/pkgconfig" "$STAGE/include" \
    "$STAGE/examples" "$STAGE/source"

cp "$DLL" "$STAGE/bin/twinvq.dll"
cp "$IMPLIB" "$STAGE/lib/$(basename "$IMPLIB")"
cp "capi/include/twinvq.h" "$STAGE/include/twinvq.h"
cp "capi/examples/twinvq_demo.c" "$STAGE/examples/twinvq_demo.c"
cp "COPYING.LGPLv2.1" "$STAGE/LICENSE"

if [ -f "capi/PACKAGE_README.md" ]; then
    cp "capi/PACKAGE_README.md" "$STAGE/README.md"
else
    cp "capi/README.md" "$STAGE/README.md"
fi

cat > "$STAGE/VERSION.txt" <<EOF
twinvq C API
version: $VERSION
target: $TARGET
profile: $PROFILE
built: $(date -u +"%Y-%m-%dT%H:%M:%SZ")
rustc: $(rustc --version)
cargo: $(cargo --version)
EOF

cat > "$STAGE/lib/pkgconfig/twinvq.pc" <<EOF
prefix=\${pcfiledir}/../..
exec_prefix=\${prefix}
libdir=\${prefix}/lib
includedir=\${prefix}/include

Name: twinvq
Description: Pure Rust VQF (TwinVQ) encoder and decoder
Version: $VERSION
Libs: -L\${libdir} -ltwinvq
Cflags: -I\${includedir}
EOF

if [ "$DO_SOURCE" = "1" ]; then
    echo "Creating source tarball..."
    tar \
        --exclude='./target' \
        --exclude='./dist' \
        --exclude='./.git' \
        --exclude='./refsoft990809.tgz' \
        --exclude='*.vqf' \
        -czf "$STAGE/source/twinvq-${VERSION}-src.tar.gz" \
        -C "$ROOT_DIR" .
else
    rmdir "$STAGE/source"
fi

if [ "$DO_DEMO" = "1" ]; then
    CC="$CC_OVERRIDE"
    if [ -z "$CC" ]; then
        case "$TARGET" in
            x86_64-pc-windows-gnu)
                CC="x86_64-w64-mingw32-gcc"
                ;;
            i686-pc-windows-gnu)
                CC="i686-w64-mingw32-gcc"
                ;;
            aarch64-pc-windows-gnullvm)
                CC="aarch64-w64-mingw32-gcc"
                ;;
            *)
                CC=""
                ;;
        esac
    fi

    if [ -n "$CC" ] && command -v "$CC" >/dev/null 2>&1; then
        echo "Compiling C demo with $CC..."
        "$CC" "$STAGE/examples/twinvq_demo.c" \
            -I"$STAGE/include" \
            -L"$STAGE/lib" \
            -ltwinvq \
            -static-libgcc \
            -o "$STAGE/bin/twinvq_demo.exe" \
            -lm
    else
        echo "warning: C demo compiler not found; skipping twinvq_demo.exe" >&2
    fi
fi

if [ "$DO_ZIP" = "1" ]; then
    if ! command -v zip >/dev/null 2>&1; then
        if ! command -v python3 >/dev/null 2>&1; then
            echo "error: neither zip nor python3 is available" >&2
            exit 1
        fi
        (cd "$OUT_DIR" && rm -f "$PKG_NAME.zip" && \
            python3 -m zipfile -c "$PKG_NAME.zip" "$PKG_NAME")
    else
        (cd "$OUT_DIR" && rm -f "$PKG_NAME.zip" && \
            zip -r -q "$PKG_NAME.zip" "$PKG_NAME")
    fi

    if command -v sha256sum >/dev/null 2>&1; then
        (cd "$OUT_DIR" && sha256sum "$PKG_NAME.zip" > "$PKG_NAME.zip.sha256")
    fi

    echo
    echo "Package: $OUT_DIR/$PKG_NAME.zip"
    if [ -f "$OUT_DIR/$PKG_NAME.zip.sha256" ]; then
        echo "SHA256:  $OUT_DIR/$PKG_NAME.zip.sha256"
    fi
else
    echo
    echo "Staged:  $STAGE"
fi
