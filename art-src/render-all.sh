#!/bin/sh
# Re-renders IdleFrame's gallery art into assets/art (needs Blender
# with an RTX/OptiX GPU). Run from the repository root.
set -e
B="${BLENDER:-/c/Program Files/Blender Foundation/Blender 5.3/blender.exe}"
ROOT="$(pwd)"
EXE="${IDLEFRAME:-$ROOT/target/release/idleframe.exe}"
mkdir -p assets/art
cargo run --release --example silver
"$EXE" --dump-art art-src --height-only > art-src/dims.txt
lh=$(grep liquid-height art-src/dims.txt | awk '{print $3}')
mh=$(grep mercury-height art-src/dims.txt | awk '{print $3}')
"$B" -b --factory-startup -P art-src/liquid.py -- liquid "$ROOT/art-src/liquid-height.png" "$lh" "$ROOT/art-src/liquid.png" 3840 384 1.6
"$B" -b --factory-startup --python-exit-code 1 -P art-src/liquid.py -- liquid2 "$ROOT/art-src/liquid-height.png" "$lh" "$ROOT/assets/art/liquid2.jpg" 3840 512 0.96
"$B" -b --factory-startup -P art-src/liquid.py -- mercury "$ROOT/art-src/mercury-height.png" "$mh" "$ROOT/art-src/mercury.png" 3840 384 1.3
python -c "
from PIL import Image
for n in ['liquid', 'mercury']:
    Image.open('art-src/' + n + '.png').convert('RGB').save('assets/art/' + n + '.jpg', quality=92, optimize=True)
"
