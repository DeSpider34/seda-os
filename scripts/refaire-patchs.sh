#!/bin/bash
# Recrée patchs/*.patch à partir de copies de travail modifiées.
#   scripts/refaire-patchs.sh <dossier contenant cosmic-comp, cosmic-files et cosmic-greeter>
set -euo pipefail
ici="$(cd "$(dirname "$(readlink -f "$0")")/.." && pwd)"
for nom in cosmic-comp cosmic-files cosmic-greeter; do
    git -C "$1/$nom" add -A -N
    git -C "$1/$nom" diff --binary HEAD > "$ici/patchs/$nom.patch"
    echo "$nom : $(git -C "$1/$nom" diff --stat HEAD | tail -n 1)"
done
