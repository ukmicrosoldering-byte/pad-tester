# Credits

**Pad Tester** is made by **Jamie / Ging** at [HTT](https://ukmicrosoldering.co.uk/?page_id=1125) ([UK Microsoldering](https://ukmicrosoldering.co.uk)).
The app code, the HTT logo and icon, the Switch Pro controller model and the thumbstick model are by Ging.

If you share, host or build on Pad Tester, please keep this file and the [LICENSE](LICENSE), and link back to
https://ukmicrosoldering.co.uk/?page_id=1125 or https://github.com/ukmicrosoldering-byte/pad-tester

## Third-party parts

| Part | Source | Licence |
|---|---|---|
| Inter font (`assets/fonts/`) | Rasmus Andersson, [rsms.me/inter](https://rsms.me/inter/) | SIL Open Font License 1.1, see `assets/fonts/LICENSE-Inter.txt` |
| Rust libraries (egui/eframe, three-d, hidapi, cpal, rfd, windows-rs and others) | [crates.io](https://crates.io), exact versions in `Cargo.lock` | Each under its own licence, mostly MIT and/or Apache-2.0 |

## Thanks

Controller protocols were worked out from public, open-source documentation:

- Linux `hid-playstation` and `hid-nintendo` drivers
- [DS4Windows](https://github.com/Ryochan7/DS4Windows)
- [dualshock-tools](https://github.com/dualshock-tools/dualshock-tools.github.io)
- [dekuNukem/Nintendo_Switch_Reverse_Engineering](https://github.com/dekuNukem/Nintendo_Switch_Reverse_Engineering)
- Microsoft's public XInput and Windows.Gaming.Input APIs

No code from Sony, Microsoft or Nintendo software is included.
