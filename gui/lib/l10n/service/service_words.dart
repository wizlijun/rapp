// The service's failures in the app's language (i18n spec §2.3): the service sends a `code` that never changes with
// the language and its own Chinese words; the app says the code in its language, or shows the words for a code it
// does not know yet (an older or newer service).
import 'package:flutter/widgets.dart';

import '../../service_client.dart' show ServiceException;
import '../words.dart';

/// [e] in the app's language.
String serviceFailure(BuildContext context, ServiceException e) {
  final w = context.serviceWords;
  return switch (e.code) {
    'busy' => w.serviceBusy,
    _ => e.message,
  };
}
