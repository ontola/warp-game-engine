#!/bin/sh
# Bake every figure for both armies, three at a time: sh all.sh [kinds...]
cd "$(dirname "$0")"
PY=${PY:-python3}
KINDS=${*:-dragon trap crown bearer knight captain wizard soldier sapper scout spy}
for k in $KINDS; do for t in sun moon; do echo "$k $t"; done; done | xargs -P 3 -L 1 sh -c "$PY pieces.py \$0 \$1 2>&1 | grep -E 'KB|Error|error' || echo failed \$0 \$1"
