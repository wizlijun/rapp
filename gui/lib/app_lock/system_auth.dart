import 'dart:io' show Platform;

import 'package:flutter/services.dart';
import 'package:local_auth/local_auth.dart';

/// Face or fingerprint, asked of the system. It only says yes or no: the password stays the lock's one real key, and
/// the hub decides what a yes opens.
abstract class SystemAuth {
  /// This device has a face or a fingerprint set up that can be asked.
  Future<bool> available();

  /// The device has a face (not only a fingerprint): the words say 面容 or 指纹.
  Future<bool> hasFace();

  /// Asks the system; [reason] is what it shows. False on cancel, failure, or any error.
  Future<bool> confirm(String reason);
}

/// Linux has no such thing, and a device without it: never available.
class UnavailableSystemAuth implements SystemAuth {
  const UnavailableSystemAuth();

  @override
  Future<bool> available() async => false;

  @override
  Future<bool> hasFace() async => false;

  @override
  Future<bool> confirm(String reason) async => false;
}

/// iOS, macOS (Touch ID), Android and Windows (Hello), through `local_auth`.
class LocalAuthSystemAuth implements SystemAuth {
  LocalAuthSystemAuth({LocalAuthentication? auth, bool? windows})
    : _auth = auth ?? LocalAuthentication(),
      _windows = windows ?? Platform.isWindows;

  final LocalAuthentication _auth;
  final bool _windows;

  Future<List<BiometricType>> _kinds() async {
    try {
      if (!await _auth.isDeviceSupported()) return const [];
      return await _auth.getAvailableBiometrics();
    } on PlatformException {
      return const [];
    } on UnimplementedError {
      return const [];
    }
  }

  @override
  Future<bool> available() async => (await _kinds()).isNotEmpty;

  @override
  Future<bool> hasFace() async => (await _kinds()).contains(BiometricType.face);

  @override
  Future<bool> confirm(String reason) async {
    // Windows Hello refuses biometricOnly (it throws); there the system's own check, with its PIN, stands.
    try {
      return await _auth.authenticate(
        localizedReason: reason,
        biometricOnly: !_windows,
        persistAcrossBackgrounding: true,
      );
    } catch (_) {
      return false; // cancelled, locked out, no hardware: back to the password
    }
  }
}

/// What the app uses on this platform.
SystemAuth defaultSystemAuth() =>
    Platform.isLinux ? const UnavailableSystemAuth() : LocalAuthSystemAuth();
