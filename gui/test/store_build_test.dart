import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/store_build.dart';

void main() {
  // Only RAPP_STORE=1 scripts/build-ios.sh passes the define: every other build keeps the input method.
  test('off unless the build says so', () => expect(storeBuild, const bool.fromEnvironment('RAPP_STORE')));
  test('a plain build is not the store one', () => expect(storeBuild, isFalse), skip: const bool.fromEnvironment('RAPP_STORE'));
}
