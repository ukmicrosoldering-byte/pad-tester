Pad Tester for Mac
==================

A Mac app has to be compiled on a Mac (Apple's tools and system libraries are only available there),
so the Mac version is built from this source with one command.

Option A - on any Mac (macOS 11 or newer):
  1. Install Apple's command line tools once:   xcode-select --install
  2. In Terminal, go to this source folder and run:   bash mac/build-mac.sh
  3. Open target/mac/Pad Tester.dmg and drag Pad Tester into Applications.
  4. First launch: right-click Pad Tester > Open (the app is not signed with an Apple Developer ID).

Option B - without a Mac: put this folder in a GitHub repository. The included workflow
(.github/workflows/mac.yml) builds the .dmg on GitHub's macOS machines; download it from the run's Artifacts.

To remove the "unidentified developer" warning for everyone, the app must be signed and notarised with an
Apple Developer ID (Apple Developer Program, 99 USD/year): codesign with the Developer ID certificate and
submit with `xcrun notarytool`, then `xcrun stapler staple`.

On a Mac: USB works for every test. Over Bluetooth, macOS (like Windows) does not expose the controller's
speaker, microphones or haptics. Allow the microphone when macOS asks, or under
System Settings > Privacy & Security > Microphone.
