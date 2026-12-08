// When a copy of a file of another device came here (session-resources spec §4.2, §16). `came` in
// `rust/conn/src/res/store.rs` goes by the same times.
import 'dart:ffi';
import 'dart:io';
import 'dart:typed_data';

import 'package:ffi/ffi.dart';

/// When the copy [path] came; [stat] is its stat, when that is known. Its modification time is that of the source, and the
/// change time moves when the system opens it on a Mac, which writes an attribute: there and on iOS it is the "date added" of
/// the file system, and the change time only where the volume has none. Works in any isolate.
DateTime cameAt(String path, [FileStat? stat]) =>
    (Platform.isMacOS || Platform.isIOS ? _added(path) : null) ?? (stat ?? FileStat.statSync(path)).changed;

typedef _GetAttrList = int Function(Pointer<Utf8> path, Pointer<Void> want, Pointer<Void> reply, int size, int options);

final _getAttrList = DynamicLibrary.process().lookupFunction<
    Int Function(Pointer<Utf8>, Pointer<Void>, Pointer<Void>, Size, UnsignedInt), _GetAttrList>('getattrlist');

/// `struct attrlist`.
const _attrListSize = 24, _bitMapCount = 5, _commonAddedTime = 0x10000000;

/// The reply: its length (4 bytes), and the seconds and nanoseconds, which are not aligned.
const _replySize = 20;

DateTime? _added(String path) => using((a) {
      final want = a<Uint8>(_attrListSize), reply = a<Uint8>(_replySize);
      want.asTypedList(_attrListSize).fillRange(0, _attrListSize, 0);
      want.cast<Uint16>().value = _bitMapCount;
      (want + 4).cast<Uint32>().value = _commonAddedTime;
      if (_getAttrList(path.toNativeUtf8(allocator: a), want.cast(), reply.cast(), _replySize, 0) != 0) return null;
      final r = reply.asTypedList(_replySize).buffer.asByteData();
      final sec = r.getInt64(4, Endian.host), nsec = r.getInt64(12, Endian.host);
      if (r.getUint32(0, Endian.host) != _replySize || sec <= 0) return null;
      return DateTime.fromMicrosecondsSinceEpoch(sec * 1000000 + nsec ~/ 1000);
    });
