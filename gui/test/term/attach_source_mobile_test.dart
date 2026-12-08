// Attachments on phones and tablets: what the rapp/ios and rapp/android channels are asked, and what their answers become.
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/android_channel.dart';
import 'package:rapp/embed/session_copy.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/term/attach_source.dart';
import 'package:rapp/term/attach_source_mobile.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  const channel = MethodChannel('test/attach');

  void answer(Future<Object?> Function(MethodCall call) handler) {
    messenger.setMockMethodCallHandler(channel, handler);
    addTearDown(() => messenger.setMockMethodCallHandler(channel, null));
  }

  /// What Flutter's own clipboard call gives.
  void flutterText(String? text) {
    messenger.setMockMethodCallHandler(
        SystemChannels.platform, (c) async => c.method == 'Clipboard.getData' && text != null ? {'text': text} : null);
    addTearDown(() => messenger.setMockMethodCallHandler(SystemChannels.platform, null));
  }

  for (final (name, mobile) in <(String, MobileChannel)>[
    ('iOS', IosChannel(channel)),
    ('Android', AndroidChannel(channel)),
  ]) {
    group(name, () {
      test('a pick says from where and gives the paths in order', () async {
        final asked = <Object?>[];
        answer((c) async {
          asked.add((c.method, (c.arguments as Map)['kind']));
          return {
            'paths': ['/t/picked/1/b.jpg', '/t/picked/2/a.jpg'],
          };
        });
        for (final kind in AttachKind.values) {
          expect(await mobile.pickAttachments(kind), ['/t/picked/1/b.jpg', '/t/picked/2/a.jpg']);
        }
        expect(asked, [('pickAttachments', 'photos'), ('pickAttachments', 'camera'), ('pickAttachments', 'files')]);
      });

      test('cancelled, or another picker is open: nothing', () async {
        answer((c) async => {'paths': <String>[]});
        expect(await mobile.pickAttachments(AttachKind.photos), isEmpty);
        answer((c) async => null);
        expect(await mobile.pickAttachments(AttachKind.photos), isEmpty);
        answer((c) async => throw PlatformException(code: 'busy'));
        expect(await mobile.pickAttachments(AttachKind.photos), isEmpty);
      });

      test('a failure is one', () async {
        answer((c) async => throw PlatformException(code: 'failed'));
        await expectLater(mobile.pickAttachments(AttachKind.files), throwsA(isA<PlatformException>()));
        answer((c) async => {'paths': <String>[], 'failed': 1});
        await expectLater(mobile.pickAttachments(AttachKind.files), throwsA(isA<PlatformException>()));
      });

      for (final (what, map, paths, why) in [
        ('some could not be had', {'paths': ['/t/a'], 'failed': 2}, ['/t/a'], '有 2 个没能加上'),
        ('one is too big', {'paths': ['/t/a'], 'tooBig': 1}, ['/t/a'], '太大了，最多 256 MB'),
        ('the only one is too big', {'paths': <String>[], 'tooBig': 1}, <String>[], '太大了，最多 256 MB'),
        ('both', {'paths': ['/t/a'], 'tooBig': 1, 'failed': 1}, ['/t/a'], '太大了，最多 256 MB；有 1 个没能加上'),
      ]) {
        test('$what: the others are not lost, and it says so', () async {
          answer((c) async => map);
          await expectLater(
              mobile.pickAttachments(AttachKind.photos),
              throwsA(isA<PickedPartly>()
                  .having((e) => e.paths, 'paths', paths)
                  .having((e) => e.why, 'why', why)));
        });
      }

      test('native says when the picker is gone and the files are being got', () async {
        Future<void> native(String method) => messenger.handlePlatformMessage(
            channel.name, channel.codec.encodeMethodCall(MethodCall(method)), (_) {});
        answer((c) async {
          if (c.method == 'hasCamera') return false;
          await native('pathChanged');
          await native('attachmentsComing');
          return {'paths': ['/t/a']};
        });
        final source = await MobileAttachSource.on(mobile);
        var told = 0;
        expect(await source.pick(AttachKind.photos, coming: () => told++), ['/t/a']);
        expect(told, 1);
        await native('attachmentsComing');
        await pumpEventQueue();
        expect(told, 1, reason: 'the pick is over');
      });

      test('the camera is there when the device has one', () async {
        Object? has = true;
        answer((c) async => c.method == 'hasCamera' ? has : fail(c.method));
        expect((await MobileAttachSource.on(mobile)).kinds, [AttachKind.photos, AttachKind.camera, AttachKind.files]);
        has = false;
        expect((await MobileAttachSource.on(mobile)).kinds, [AttachKind.photos, AttachKind.files]);
        messenger.setMockMethodCallHandler(channel, null);
        expect((await MobileAttachSource.on(mobile)).kinds, [AttachKind.photos, AttachKind.files]);
      });

      test('the source is the channel, and what it gives are copies', () async {
        answer((c) async => c.method == 'hasCamera' ? false : {'paths': ['/t/a']});
        final source = await MobileAttachSource.on(mobile);
        expect(await source.pick(AttachKind.files), ['/t/a']);
        expect(source.givesCopies, isTrue);
      });
    });
  }

  test('iOS: rApp may not use the camera: it says where to change that', () async {
    answer((c) async => throw PlatformException(code: 'no_camera'));
    await expectLater(IosChannel(channel).pickAttachments(AttachKind.camera),
        throwsA(isA<PickedPartly>().having((e) => e.why, 'why', '相机没有开放给 rApp，去系统设置里打开')));
  });

  test('Android: the sessions are kept while the picker is up', () async {
    final android = AndroidChannel(channel);
    final up = <bool>[];
    answer((c) async {
      up.add(android.systemUiActive);
      return null;
    });
    await android.pickAttachments(AttachKind.camera);
    expect(up, [true]);
    expect(android.systemUiActive, isFalse);
  });

  group('the clipboard', () {
    test('on iOS is one call; the text beside an image comes with it', () async {
      flutterText('not asked');
      Object? held;
      answer((c) async => c.method == 'clipboard' ? held : fail(c.method));
      Future<SessionCopy?> read() => IosChannel(channel).readClipboardCopy();
      expect(await read(), isNull);
      held = {'kind': 'text', 'text': '你好'};
      expect((await read())!.text, '你好');
      held = {'kind': 'image', 'bytes': Uint8List.fromList([1, 2])};
      expect((await read())!.bytes, [1, 2]);
      held = {'kind': 'image', 'bytes': Uint8List(1), 'text': '1\t2'};
      expect((await read())!.text, '1\t2');
      held = {'kind': 'files', 'files': ['/t/picked/1/a.pdf']};
      expect((await read())!.files, ['/t/picked/1/a.pdf']);
    });

    test('on iOS keeps a JPEG one', () async {
      answer((c) async => {'kind': 'image', 'uti': 'public.jpeg', 'bytes': Uint8List(1)});
      expect((await IosChannel(channel).readClipboardCopy())!.uti, 'public.jpeg');
    });

    test('on iOS: files there is no copy of are not passed over in silence', () async {
      Object? held = {'kind': 'files', 'files': <String>[], 'tooBig': 1, 'failed': 0};
      answer((c) async => held);
      Matcher partly(List<String> paths, String why) => throwsA(
          isA<PickedPartly>().having((e) => e.paths, 'paths', paths).having((e) => e.why, 'why', why));
      Future<SessionCopy?> read() => IosChannel(channel).readClipboardCopy();
      await expectLater(read(), partly([], '太大了，最多 256 MB'));
      held = {'kind': 'files', 'files': ['/t/a'], 'tooBig': 0, 'failed': 2};
      await expectLater(read(), partly(['/t/a'], '有 2 个没能加上'));
      held = {'kind': 'files', 'files': <String>[], 'tooBig': 0, 'failed': 1};
      await expectLater(read(), throwsA(isA<PlatformException>()));
      held = {'kind': 'files', 'files': ['/t/a'], 'tooBig': 0, 'failed': 0};
      expect((await read())!.files, ['/t/a']);
    });

    test('on Android is the image, else the text', () async {
      Object? held = {'kind': 'image', 'uti': 'public.png', 'bytes': Uint8List.fromList([1, 2])};
      answer((c) async => c.method == 'clipboardRead' ? held : fail(c.method));
      Future<SessionCopy?> read() => AndroidChannel(channel).readClipboardCopy();
      flutterText(null);
      expect((await read())!.bytes, [1, 2]);
      flutterText('合计 5');
      expect((await read())!.text, '合计 5');
      held = null;
      expect((await read())!.text, '合计 5');
      flutterText(null);
      expect(await read(), isNull);
    });
  });
}
