/// The App Store build (`RAPP_STORE=1 scripts/build-ios.sh`): no 雾凇 data (GPL-3.0, not ours to ship there) and no
/// WeChat speech engine, so the built-in input method and its settings are gone. Every other build leaves it false.
const storeBuild = bool.fromEnvironment('RAPP_STORE');
