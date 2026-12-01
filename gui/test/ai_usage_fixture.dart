// The AI usage snapshot of the device-tokens spec's example, as a device sends it.
Map<String, dynamic> aiSnapshot({int at = 1796114000, bool backfilling = false, String currency = 'USD', double perUsd = 1}) => {
      'at': at,
      'backfilling': backfilling,
      'currency': currency,
      'per_usd': perUsd,
      'priced_at': '2026-12-01',
      'subscriptions': [
        {
          'provider': 'claude', 'name': 'Claude Code', 'plan': 'claude-max-20x', 'plan_source': 'auto',
          'caps': ['quota', 'usage', 'activity', 'model'],
          'windows': [
            {'kind': '5h', 'used_pct': 62, 'resets_at': 1796122000, 'read_at': 1796113900, 'level': 'ok'},
            {'kind': 'week', 'used_pct': 41, 'resets_at': 1796400000, 'read_at': 1796113900, 'level': 'ok', 'eta_min': 40},
          ],
          'level': 'warn', 'read_at': 1796113900, 'account': '9f2c', 'account_hint': 'b…@example.com', 'quota_link': true,
          'monthly_fee': {'amount': 200, 'currency': 'USD'},
        },
        {
          'provider': 'codex', 'name': 'Codex', 'plan': 'chatgpt-pro', 'plan_source': 'auto',
          'caps': ['quota', 'usage', 'activity', 'model', 'plan'],
          'windows': [
            {'kind': '5h', 'used_pct': 18, 'resets_at': 1796124000, 'read_at': 1796113000, 'level': 'ok'},
          ],
          'level': 'ok', 'read_at': 1796113000,
        },
        {
          'provider': 'agy', 'name': 'agy', 'plan': 'unknown', 'plan_source': 'auto', 'caps': ['quota', 'activity'],
          'windows': [], 'level': 'ok', 'read_at': null, 'quota_link': false,
        },
      ],
      'today': {
        'date': '2026-12-01', 'tasks': 7, 'busy_min': 372, 'work_min': 690,
        'tokens': {'input': 1200000, 'cache_write': 300000, 'cache_read': 9000000, 'output': 3600000},
        'by_model': [
          {'provider': 'claude', 'model': 'claude-opus-5-5', 'tokens': {'input': 0, 'cache_write': 0, 'cache_read': 0, 'output': 0}, 'usd': 35.2},
          {'provider': 'claude', 'model': 'claude-sonnet-5', 'tokens': {}, 'usd': 2.1},
          {'provider': 'codex', 'model': 'gpt-5-codex', 'tokens': {}, 'usd': 4.0},
        ],
        'by_provider': {
          'claude': {'usd': 37.3, 'unpriced': false},
          'codex': {'usd': 4, 'unpriced': false},
        },
        'cost': {'currency': 'USD', 'equiv': 41.3},
      },
      'week': {'tasks': 31, 'busy_min': 1710, 'work_min': 2940, 'tokens': {}, 'by_provider': {}, 'cost': {'currency': 'USD', 'equiv': 262}},
      'month': {
        'tasks': 118, 'busy_min': 6120, 'work_min': 10800, 'tokens': {}, 'by_provider': {},
        'cost': {'currency': 'USD', 'equiv': 1050}, 'fee_usd': 200,
      },
      'detected': [
        {'provider': 'claude', 'name': 'Claude Code', 'found': true, 'last_used': 1796113800, 'supported': true, 'caps': ['quota', 'usage', 'activity', 'model']},
        {'provider': 'codex', 'name': 'Codex', 'found': true, 'last_used': 1796110400, 'supported': true, 'caps': ['quota', 'usage', 'activity', 'model', 'plan']},
        {'provider': 'agy', 'name': 'agy', 'found': true, 'last_used': 1795941200, 'supported': true, 'caps': ['quota', 'activity']},
        {'provider': 'gemini', 'name': 'Gemini CLI', 'found': true, 'supported': false, 'caps': []},
        {'provider': 'opencode', 'name': 'opencode', 'found': false, 'supported': false, 'caps': []},
      ],
      'config': aiConfig(),
      'config_detected': true,
    };

Map<String, dynamic> aiConfig() => {
      'version': 1,
      'subscriptions': [
        {'provider': 'claude', 'on': true, 'plan': 'auto', 'monthly_fee': {'amount': 200, 'currency': 'USD'}},
        {'provider': 'codex', 'on': true, 'plan': 'auto'},
        {'provider': 'agy', 'on': true, 'plan': 'auto'},
        {'provider': 'gemini', 'on': false},
        {'provider': 'opencode', 'on': false},
      ],
      'currency': 'USD',
    };

/// A subscription with one 5-hour window, for 需要你.
Map<String, dynamic> aiSub(String provider, double used, {String level = 'ok', String? account, int readAt = 1796113900,
        int resetsAt = 1796122000, String plan = 'claude-max-20x'}) =>
    {
      'provider': provider, 'name': provider, 'plan': plan, 'plan_source': 'auto', 'caps': ['quota'],
      'windows': [
        {'kind': '5h', 'used_pct': used, 'resets_at': resetsAt, 'read_at': readAt, 'level': level},
      ],
      'level': level, 'read_at': readAt, 'account': ?account,
    };
