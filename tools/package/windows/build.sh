#!/usr/bin/env bash
# Copyright (C) 2026 ItsAlphaNeon
# SPDX-License-Identifier: GPL-3.0-or-later
# This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

# Builds ONIRIQUE Studio's Windows installer (docs/installers.md): the .msi (Package.wxs, UI.wxs). Needs WiX 6.0.2 and its
# Util extension:
#
#   dotnet tool install --global wix --version 6.0.2
#   wix extension add -g WixToolset.Util.wixext/6.0.2
#
# (WiX 7 asks for its maintainers' licence to be accepted; 6.0.2 doesn't.) The art is tools/package/art.py's, kept in
# the repository.
#
#   build.sh <program.exe> <version> <out>
#
# Writes <out>/ONIRIQUE-Studio-Setup.msi.
set -euo pipefail

if [ $# -ne 3 ]; then
  echo "usage: $0 <program.exe> <version> <out>" >&2
  exit 2
fi
program=$1 version=$2 out=$3 base=ONIRIQUE-Studio-Setup
here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)

# Windows Installer compares the first three numbers of a version, each at most 255.255.65535: 0.1.0 is one as it is.
msiversion=${version%%[-+]*}

# An absolute path: WiX reads a relative one from the .wxs file's folder, not this one's.
program="$(cd "$(dirname "$program")" && pwd)/$(basename "$program")"

# WiX is a Windows program: give it Windows paths.
win() { if command -v cygpath >/dev/null; then cygpath -w "$1"; else echo "$1"; fi; }

mkdir -p "$out"
out=$(cd "$out" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

wix build -arch x64 -ext WixToolset.Util.wixext \
  -d Version="$version" -d MsiVersion="$msiversion" \
  -d ProgramFile="$(win "$program")" -d Art="$(win "$here/art/stable")" -d Icon="$(win "$root/crates/os-app/assets/lemonstudio.ico")" \
  -intermediatefolder "$(win "$work/msi")" \
  -o "$(win "$out/$base.msi")" \
  "$(win "$here/Package.wxs")" "$(win "$here/UI.wxs")"

rm -f "$out/$base.wixpdb"
echo "built $out/$base.msi ($version, as $msiversion for Windows Installer)"
