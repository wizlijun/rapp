// The blanks of a service's coded words (i18n spec §2.3): `args` is an object sent next to a `code`.

/// [v] (a reply's `args`) as a map; empty when it is not one.
Map<String, Object?> argsOf(Object? v) => v is Map ? {for (final e in v.entries) '${e.key}': e.value} : const {};

/// The blank [k] as text; empty when it is missing.
String argText(Map<String, Object?> a, String k) {
  final v = a[k];
  return v == null ? '' : '$v';
}

/// The blank [k] as a whole number; 0 when it is missing or not a number.
int argInt(Map<String, Object?> a, String k) {
  final v = a[k];
  return v is num ? v.toInt() : int.tryParse('${v ?? ''}') ?? 0;
}

/// The blank [k] as a number; 0 when it is missing or not a number.
double argNum(Map<String, Object?> a, String k) {
  final v = a[k];
  return v is num ? v.toDouble() : double.tryParse('${v ?? ''}') ?? 0;
}
