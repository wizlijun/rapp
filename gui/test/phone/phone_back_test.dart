import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/phone/phone_nav.dart';

void main() {
  test('phoneBackStep: the writing panel, then home, then the system', () {
    expect(phoneBackStep(now: PhoneView.session, composer: true), PhoneBack.closeComposer);
    expect(phoneBackStep(now: PhoneView.session, composer: false), PhoneBack.home);
    expect(phoneBackStep(now: PhoneView.settings, composer: false), PhoneBack.home);
    expect(phoneBackStep(now: PhoneView.devices, composer: true), PhoneBack.home);
    expect(phoneBackStep(now: PhoneView.assistant, composer: false), PhoneBack.home);
    expect(phoneBackStep(now: PhoneView.files, composer: false), PhoneBack.home);
    expect(phoneBackStep(now: PhoneView.home, composer: false), PhoneBack.toSystem);
  });

}
