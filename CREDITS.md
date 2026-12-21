# Credits

**Pad Tester** is made by **Jamie / Ging** at [HTT](https://ukmicrosoldering.co.uk/?page_id=1125) ([UK Microsoldering](https://ukmicrosoldering.co.uk)).
The app code, the HTT logo and icon, and the thumbstick model (`assets/models/switch_pro_thumbstick.stl`) are by Ging.

If you share, host or build on Pad Tester, please keep this file and the [LICENSE](LICENSE), and link back to
https://ukmicrosoldering.co.uk/?page_id=1125 or https://github.com/ukmicrosoldering-byte/pad-tester

## 3D controller models

The MIT licence covers Pad Tester's code. The 3D models below are by other creators and stay under their own licences.
Each one was adapted for Pad Tester: split into separately moving buttons, sticks and triggers, and posed and scaled to fit the app.
The Blender scripts that did this are in `assets/`. The controller pictures in `assets/pads/` are renders of these same models.

| File | Original model | Creator | Licence | Changes made |
|---|---|---|---|---|
| `assets/dualsense.glb`, `assets/pads/ps5.png` | [Playstation 5 Dualsense](https://sketchfab.com/3d-models/playstation-5-dualsense-878c1f882808477ab81c2fe86d5a3936) | [AHarmlessPotato](https://sketchfab.com/AHarmlessPotato) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | Split into parts and rigged (`rig_blender.py`); picture rendered from it |
| `assets/dualshock4.glb`, `assets/pads/ps4.png` | [DualShock 4 PlayStation Controller](https://sketchfab.com/3d-models/dualshock-4-playstation-controller-e3c2f0dc16524fc19cdde45bad1de1a9) | [shaielwolf](https://sketchfab.com/shaielwolf) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | Split into parts and rigged; picture rendered from it |
| `assets/xbox_one.glb`, `assets/pads/xone.png`, and the A/B/X/Y buttons on all Xbox models | [Xbox Inalambric Controller (White)](https://sketchfab.com/3d-models/xbox-inalambric-controller-white-f18a70fc10414ef5a39b55de68f12823) | [Chistodrako (oscar.lopez.riviello)](https://sketchfab.com/oscar.lopez.riviello) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | Split, rescaled and rigged (`rig_xbox_one_white_blender.py`); D-pad split; A/B/X/Y buttons and its textures reused on the Series and Elite models (`transplant_xbox_abxy_blender.py`) |
| `assets/switch_pro.glb`, `assets/pads/pro.png` | [Nintendo Switch Pro Controller](https://sketchfab.com/3d-models/nintendo-switch-pro-controller-7b739b6bde5445e3ba4b861ed84fdfdf) | [wffefefefesfrte4t4](https://sketchfab.com/wffefefefesfrte4t4) | [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) | Cut into parts, new UVs and baked texture, redrawn logo and legends, rebuilt buttons, Ging's own thumbsticks, smoothed shell, D-pad split (`switch_pro_*.py`) |
| `assets/xbox_series.glb`, `assets/xbox_elite.glb`, `assets/pads/xsx.png`, `assets/pads/elite.png` | From a 3D model set licensed to Ging | — | **Not covered by the MIT licence.** Don't reuse these files outside Pad Tester. | Rigged by `rig_xbox_blender.py` |

These are fan-made models of Sony, Microsoft and Nintendo controllers, and none of these companies made or endorses them.

## Other third-party parts

| Part | Source | Licence |
|---|---|---|
| Inter font (`assets/fonts/`) | Rasmus Andersson, [rsms.me/inter](https://rsms.me/inter/) | SIL Open Font License 1.1, see `assets/fonts/LICENSE-Inter.txt` |
| Rust libraries (egui/eframe, three-d, hidapi, cpal, rfd, windows-rs and others) | [crates.io](https://crates.io), exact versions in `Cargo.lock` | Each under its own licence, mostly MIT and/or Apache-2.0 |

## Thanks

Controller protocols were worked out from public, open-source documentation:

- Linux `hid-playstation` and `hid-nintendo` drivers
- [DS4Windows](https://github.com/schmaldeo/DS4Windows)
- [dualshock-tools](https://github.com/dualshock-tools/dualshock-tools.github.io)
- [dekuNukem/Nintendo_Switch_Reverse_Engineering](https://github.com/dekuNukem/Nintendo_Switch_Reverse_Engineering)
- Microsoft's public XInput and Windows.Gaming.Input APIs

No code from Sony, Microsoft or Nintendo software is included.
