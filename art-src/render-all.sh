#!/bin/sh
# Re-renders all of IdleFrame's path-traced art into assets/art (needs Blender
# with an RTX/OptiX GPU). Run from the repository root.
set -e
B="${BLENDER:-/c/Program Files/Blender Foundation/Blender 5.3/blender.exe}"
ROOT="$(pwd)"
EXE="${IDLEFRAME:-$ROOT/target/release/idleframe.exe}"
"$EXE" --dump-art art-src --long 2400 > art-src/dims.txt
mkdir -p assets/art
grep -E 'thorn-(left|right)\.json' art-src/dims.txt | while read -r json dims rest; do
  name=$(echo "$json" | sed "s/.*[\\\/]//; s/\.json$//")
  w=${dims%x*}; h=${dims#*x}
  "$B" -b --factory-startup -P art-src/chrome.py -- "$ROOT/art-src/$name.ply" "$ROOT/assets/art/$name.png" "$w" "$h" 512
done
# the full-screen chrome spreads, over their dark backdrops
"$EXE" --dump-art art-src --height-only --spread sigil,seraph,nova
for t in sigil seraph nova; do
  "$B" -b --factory-startup -P art-src/chrome.py -- "$ROOT/art-src/$t-spread.ply" "$ROOT/art-src/$t-spread.png" 3840 3840 384
  python art-src/backdrop.py "$t" "art-src/$t-spread.png" "assets/art/$t.jpg"
done
lh=$(grep liquid-height art-src/dims.txt | awk '{print $3}')
mh=$(grep mercury-height art-src/dims.txt | awk '{print $3}')
"$B" -b --factory-startup -P art-src/liquid.py -- liquid "$ROOT/art-src/liquid-height.png" "$lh" "$ROOT/art-src/liquid.png" 3840 384 1.6
"$B" -b --factory-startup -P art-src/liquid.py -- mercury "$ROOT/art-src/mercury-height.png" "$mh" "$ROOT/art-src/mercury.png" 3840 384 1.3
python -c "
from PIL import Image
for n in ['liquid', 'mercury']:
    Image.open('art-src/' + n + '.png').convert('RGB').save('assets/art/' + n + '.jpg', quality=92, optimize=True)
"
