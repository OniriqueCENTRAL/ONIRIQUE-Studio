#!/usr/bin/env bash
# Copyright (C) 2026 ONIRIQUE
# SPDX-License-Identifier: GPL-3.0-or-later
# This file is part of Lemon Studio: https://github.com/ItsAlphaNeon/Lemon-Studio

# Compile et publie ONIRIQUE Studio pour Windows. À lancer depuis Git Bash, avec Rust (cibles x86_64 et i686), libclang
# (LIBCLANG_PATH), Python et Inno Setup 7 :
#
#   bash tools/package/publier.sh             compile et fabrique l'installeur dans dist/, sans rien envoyer
#   bash tools/package/publier.sh en-ligne    met dist/ en ligne sur onirique.store
#
# Avant : monter la version dans Cargo.toml, écrire tools/package/nouveautes.txt (une ligne par nouveauté, montrée par la mise
# à jour), commiter, compiler et essayer dist/. Puis, avant « en-ligne », pousser le commit et son étiquette v<version> : la GPL
# demande les sources exactes de chaque version distribuée. Les copies installées lisent telechargement/studio/stable.json,
# vérifient sa signature et se remplacent elles-mêmes.
set -euo pipefail
stop() { echo "$1" >&2; exit 1; }
cd "$(dirname "$0")/../.."

DISTANT=/var/www/site/telechargement/studio
SITE=https://onirique.store/telechargement/studio
SOURCES=https://github.com/OniriqueCENTRAL/ONIRIQUE-Studio
# La clé publique des mises à jour ONIRIQUE (onirique-signer --cle-publique).
CLE=MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAEYI0XKb7RVXy2pMznMYxvMYF4KWSlPZYAWx9iuRBgayhDyRTWkjo6d0RbcKKbAv+Y9zH8uKNNpUOKd2jmBF8HkQ==
VERSION=${VERSION:-$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)}
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || stop "Version illisible dans Cargo.toml : $VERSION"
PROGRAMME=ONIRIQUE-Studio-$VERSION.exe
COMMIT=$(git rev-parse HEAD)
PY=${PY:-python}

if [ "${1:-}" != en-ligne ]; then
  [ -z "$(git status --porcelain)" ] || stop "Des modifications ne sont pas commitées : git commit, puis relancez."
  "$PY" -c "" || stop "Python est introuvable : PY=<chemin de python.exe>."
  ici=$(cygpath -m "$PWD"); T=$ici/target/publication
  export LEMON_CHANNEL=stable LEMON_VERSION=$VERSION LEMON_UPDATE_KEY=$CLE CARGO_INCREMENTAL=0 CARGO_TARGET_DIR=$T
  # Les chemins de ce PC (et le nom de la session Windows) ne partent pas dans le programme.
  cargo_ici=$(cygpath -w "${CARGO_HOME:-$HOME/.cargo}")
  export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$(cygpath -w "$ici")=onirique-studio"$'\x1f'"--remap-path-prefix=$cargo_ici=cargo"
  cargo build --release --locked -p updater
  cargo build --release --locked -p os-vst2-bridge --bin lemonstudio-bridge32 --target i686-pc-windows-msvc
  export LEMON_UPDATER=$T/release/lemonstudio-updater.exe LEMON_BRIDGE32=$T/i686-pc-windows-msvc/release/lemonstudio-bridge32.exe
  cargo build --release --locked -p lemonstudio --bin lemonstudio
  rm -rf dist; mkdir dist
  cp "$T/release/lemonstudio.exe" "dist/$PROGRAMME"
  "$LOCALAPPDATA/Programs/Inno Setup 7/ISCC.exe" //Qp "//DVersion=$VERSION" "//DProgramme=$(cygpath -w "$PWD/dist/$PROGRAMME")" "//O$(cygpath -w "$PWD/dist")" tools/package/windows/ONIRIQUE-Studio.iss
  "$PY" - "$VERSION" "$COMMIT" "$SITE/$PROGRAMME" "dist/$PROGRAMME" "$SOURCES/releases/tag/v$VERSION" > dist/stable.json <<'P'
import datetime, hashlib, json, sys
version, commit, url, fichier, page = sys.argv[1:]
octets = open(fichier, "rb").read()
notes = [l.strip() for l in open("tools/package/nouveautes.txt", encoding="utf-8") if l.strip()]
print(json.dumps({"channel": "stable", "version": version, "commit": commit, "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    "page": page, "notes": notes, "assets": {"windows-x86_64": {"url": url, "size": len(octets), "sha256": hashlib.sha256(octets).hexdigest()}}}, indent=1))
P
  ls -l dist
  exit
fi

HOTE=$(git config onirique.serveur) || stop "Le serveur n'est pas connu : git config onirique.serveur <compte@serveur>."
[ -f "dist/$PROGRAMME" ] && [ -f dist/ONIRIQUE-Studio-Setup.exe ] || stop "Rien à publier pour $VERSION : lancez d'abord le script sans « en-ligne »."
grep -q "\"commit\": \"$COMMIT\"" dist/stable.json || stop "dist/ vient d'un autre commit : recompilez."
[ "$(git ls-remote origin "refs/tags/v$VERSION" | cut -f1)" = "$COMMIT" ] || stop "Les sources de v$VERSION ne sont pas publiées : git push origin HEAD:main, puis git push origin v$VERSION."
# Les fichiers d'abord (nom provisoire, puis renommés), l'annonce et sa signature en dernier, ensemble.
ssh -o BatchMode=yes "$HOTE" "mkdir -p $DISTANT"
scp -q -o BatchMode=yes "dist/$PROGRAMME" "$HOTE:$DISTANT/.$PROGRAMME.part"
scp -q -o BatchMode=yes dist/ONIRIQUE-Studio-Setup.exe "$HOTE:$DISTANT/.setup.part"
scp -q -o BatchMode=yes dist/stable.json "$HOTE:$DISTANT/.stable.json.part"
ssh -o BatchMode=yes "$HOTE" "set -e; cd $DISTANT; onirique-signer 'ONIRIQUE Studio' '$VERSION' .stable.json.part > .stable.json.sig.part
  chmod 644 .*.part; mv -f '.$PROGRAMME.part' '$PROGRAMME'; mv -f .setup.part ONIRIQUE-Studio-Setup.exe; mv -f .stable.json.sig.part stable.json.sig; mv -f .stable.json.part stable.json
  ls -t ONIRIQUE-Studio-[0-9]*.exe | tail -n +3 | xargs -r rm -f"
echo "Publié : ONIRIQUE Studio $VERSION"
sha256sum dist/ONIRIQUE-Studio-Setup.exe
