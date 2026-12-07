import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/store_build.dart';
import 'package:rapp/ui/tokens.dart';

// The second half runs with: flutter test --dart-define=RAPP_STORE=true test/store_build_test.dart
void main() {
  test('a plain build is not the store one', () {
    expect(storeBuild, isFalse);
    expect(tokensFor(RappTheme.matrix).overviewArtAsset, isNotNull);
  }, skip: storeBuild);

  test('the store build points at none of the theme pictures', () {
    for (final t in RappTheme.values) {
      expect(tokensFor(t).overviewArtAsset, isNull);
    }
  }, skip: !storeBuild);
}
