// What the character round table's page is given each time (iOS spec §6, `rt.feed`): the hub's own `chat ls` and
// `metric ls` as they came, and what went wrong, if anything. The page draws it; nothing here is worked out again.
import '../chat/chat_model.dart';
import '../chat/metric_bar.dart';

/// Why the table could not be fed afresh (spec §6, §14): the page keeps the last one, dimmed, with a line on top.
enum CharTableError {
  /// rApp does not reach the center service.
  hub('hub'),

  /// Not one computer in the hub's list is online.
  noneOnline('none_online'),
  failed('failed'),
  timeout('timeout');

  const CharTableError(this.kind);

  /// The page's word for it.
  final String kind;
}

/// One `rt.feed`: `{v: 1, chat, metric, error}`. [metric] not yet known: `{}`. [error]: `{kind, message}`, else null.
Map<String, Object?> charTableFeed({
  required ChatBoard board,
  MetricBoard? metric,
  CharTableError? error,
  String message = '',
}) =>
    {
      'v': 1,
      'chat': board.raw,
      'metric': metric?.raw ?? const <String, Object?>{},
      'error': error == null ? null : {'kind': error.kind, 'message': message},
    };
