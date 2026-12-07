# Post-process switch_pro.glb: drop normal + metal/rough maps (blotchy), darken and smooth base colour.
import json, struct, sys, io
from PIL import Image, ImageFilter, ImageEnhance
src, dst, dark = sys.argv[1], sys.argv[2], float(sys.argv[3])
newtex = sys.argv[4] if len(sys.argv) > 4 else None
b = open(src, 'rb').read()
n = struct.unpack('<I', b[12:16])[0]; j = json.loads(b[20:20+n]); bo = 20 + n + 8
blen = struct.unpack('<I', b[20+n:24+n])[0]; binb = b[bo:bo+blen]
views = [binb[v.get('byteOffset', 0):v.get('byteOffset', 0)+v['byteLength']] for v in j['bufferViews']]
m = next(x for x in j['materials'] if 'baseColorTexture' in x.get('pbrMetallicRoughness', {}))
base_tex = m['pbrMetallicRoughness']['baseColorTexture']['index']
img_i = j['textures'][base_tex]['source']
m.pop('normalTexture', None); m['pbrMetallicRoughness'].pop('metallicRoughnessTexture', None)
m['pbrMetallicRoughness']['metallicFactor'] = 0.0
m['pbrMetallicRoughness']['roughnessFactor'] = 0.75
im = Image.open(newtex).convert('RGB') if newtex else Image.open(io.BytesIO(views[j['images'][img_i]['bufferView']])).convert('RGB')
# (no median filter: it smeared the atlas background into the UV seams)
if not newtex: im = ImageEnhance.Brightness(im).enhance(dark)
out = io.BytesIO(); im.save(out, 'JPEG', quality=88); views[j['images'][img_i]['bufferView']] = out.getvalue()
# keep only the base colour image/texture
keep_views = set(range(len(views))) - {j['images'][k]['bufferView'] for k in range(len(j['images'])) if k != img_i}
j['images'] = [j['images'][img_i]]; j['textures'] = [{'sampler': 0, 'source': 0}]
m['pbrMetallicRoughness']['baseColorTexture']['index'] = 0
remap = {}; newv = []; blob = bytearray()
for i, v in enumerate(j['bufferViews']):
    if i not in keep_views: continue
    while len(blob) % 4: blob.append(0)
    v = dict(v); v['byteOffset'] = len(blob); v['byteLength'] = len(views[i]); blob += views[i]
    remap[i] = len(newv); newv.append(v)
j['bufferViews'] = newv
for a in j['accessors']: a['bufferView'] = remap[a['bufferView']]
j['images'][0]['bufferView'] = remap[j['images'][0]['bufferView']]
while len(blob) % 4: blob.append(0)
j['buffers'][0]['byteLength'] = len(blob)
js = json.dumps(j).encode(); js += b' ' * ((4 - len(js) % 4) % 4)
total = 12 + 8 + len(js) + 8 + len(blob)
o = struct.pack('<III', 0x46546C67, 2, total) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(blob), 0x004E4942) + blob
open(dst, 'wb').write(o); print(len(b), '->', len(o))
