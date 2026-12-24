import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/roundtable/roundtable_next.dart';

import 'fake_rt.dart';

ChatBoard board(List<Map<String, Object?>> hosts) => ChatBoard.fromJson({'hosts': hosts});

void main() {
  test('next_goes_needs_you_then_news', () {
    final b = board([
      hostJson('a', 0, status: 'news', last: {'at': 300, 'text': 'x', 'who': 'host'}),
      hostJson('b', 1, status: 'needs_you', since: 200, ask: {'msg': '?', 'seq': 1}),
      hostJson('c', 2, status: 'news', last: {'at': 100, 'text': 'y', 'who': 'host'}),
      hostJson('d', 3, status: 'needs_you', since: 50, ask: {'msg': '?', 'seq': 2}),
      hostJson('e', 4, status: 'working'),
    ]);
    // Waiting first, the longest waiting first; then news, the earliest first. Working is never next.
    expect([for (final h in rtNextQueue(b)) h.device], ['d', 'b', 'c', 'a']);
    expect(rtNext(b)?.device, 'd');
    // From d's chat the next is the one after it.
    expect(rtNext(b, after: 'd')?.device, 'b');
    expect(rtNext(board([hostJson('e', 0, status: 'idle')])), isNull);
  });

  test('the card is the longest waiting', () {
    final b = board([
      hostJson('a', 0, status: 'needs_you', since: 500, ask: {'msg': 'A?', 'seq': 1}),
      hostJson('b', 1, status: 'needs_you', since: 100, ask: {'msg': 'B?', 'seq': 1}),
    ]);
    expect(rtCardHost(b)?.device, 'b');
    expect(rtCardHost(board([hostJson('a', 0, status: 'news')])), isNull);
  });
}
