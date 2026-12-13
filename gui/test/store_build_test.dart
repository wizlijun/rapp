import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/store_build.dart';

void main() {
  test('a plain build is not the store one', () {
    expect(storeBuild, isFalse);
  });
}
