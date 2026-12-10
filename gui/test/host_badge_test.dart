import 'dart:convert';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/ui/host_avatar.dart';
import 'package:rapp/ui/host_badge.dart';
import 'package:rapp/ui/host_profile_page.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/tokens.dart';

import 'ui/host_settings_page_test.dart' show FakeLink;

/// A 1×1 PNG.
const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==';

Map<String, dynamic> profile({bool avatar = true}) => {
      'name': 'Taichi Mori',
      'ledger': false,
      'at': 1,
      'today': <String, dynamic>{},
      'avatar': avatar ? {'tag': 't1', 'mime': 'image/png', 'data': png} : null,
    };

Future<void> show(WidgetTester tester, HostProfiles? profiles) async {
  await tester.pumpWidget(MaterialApp(
    theme: themeDataFor(RappTheme.matrix),
    builder: profiles == null ? null : (_, child) => HostProfilesScope(profiles: profiles, child: child!),
    home: const Scaffold(body: Center(child: HostBadge(deviceId: 'dev1'))),
  ));
  await tester.pump();
  await tester.pump();
}

void main() {
  testWidgets('no profile: the Host word', (tester) async {
    await show(tester, null);
    expect(find.byKey(const Key('host-badge')), findsOneWidget);
    expect(find.text('Host'), findsOneWidget);
  });

  testWidgets('a fetcher that throws at once does not notify during the build', (tester) async {
    await show(tester, HostProfiles((id, tag) => throw StateError('service not running')));
    expect(tester.takeException(), isNull);
    expect(find.byKey(const Key('host-badge')), findsOneWidget);
  });

  testWidgets('a profile without a picture: the Host word', (tester) async {
    await show(tester, HostProfiles((id, tag) async => profile(avatar: false)));
    expect(find.byKey(const Key('host-badge')), findsOneWidget);
    expect(find.byType(HostAvatar), findsNothing);
  });

  testWidgets('a profile with a picture: the avatar, and a tap opens the profile', (tester) async {
    final asked = <String>[];
    final profiles = HostProfiles((id, tag) async {
      asked.add(id);
      return profile();
    });
    await show(tester, profiles);
    expect(asked, ['dev1']);
    expect(base64Encode(profiles.avatarOf('dev1')!), png);
    expect(find.byType(HostAvatar), findsOneWidget);
    expect(find.text('Host'), findsNothing);
    await tester.tap(find.byType(HostBadge));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(HostProfilePage), findsOneWidget);
  });

  testWidgets('badge_opens_settings', (tester) async {
    final profiles = HostProfiles((id, tag) async => profile());
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (_, child) => HostProfilesScope(profiles: profiles, child: HostSettingsScope(link: FakeLink(), child: child!)),
      home: const Scaffold(body: Center(child: HostBadge(deviceId: 'dev1'))),
    ));
    await tester.pump();
    await tester.pump();
    await tester.tap(find.byType(HostBadge));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(HostSettingsPage), findsOneWidget);
    expect(find.byType(HostProfilePage), findsNothing);
  });
}
