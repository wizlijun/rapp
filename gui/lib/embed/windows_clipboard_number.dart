import 'dart:ffi';

/// Windows' clipboard change number (`GetClipboardSequenceNumber`); null where it cannot be had.
int? windowsClipboardNumber() {
  try {
    final number = _number ??= DynamicLibrary.open('user32.dll')
        .lookupFunction<Uint32 Function(), int Function()>('GetClipboardSequenceNumber');
    final n = number();
    return n == 0 ? null : n; // 0: no access to the clipboard
  } catch (_) {
    return null;
  }
}

int Function()? _number;
