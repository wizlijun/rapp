// Host settings: `host_get`, `host_set`, `host_init` and `host_cron`, in the app's language (i18n spec §2.3).
import 'service_args.dart';
import 'service_l10n.dart';

/// [code] filled with [args] in [w]'s language; null for a code this area does not have.
String? hostWord(ServiceL10n w, String code, Map<String, Object?> args) => switch (code) {
    // host_get / host_set / host_init (rust/service/src/host/settings.rs, serve.rs)
    'hset_slow' => w.svcHsetSlow,
    'hset_write_slow' => w.svcHsetWriteSlow,
    'hset_kept' => w.svcHsetKept,
    'hset_file_bad_json' => w.svcHsetFileBadJson(argText(args, 'file'), argText(args, 'error')),
    'hset_file_unreadable' => w.svcHsetFileUnreadable(argText(args, 'file'), argText(args, 'error')),
    'hset_avatar_not_base64' => w.svcHsetAvatarNotBase64,
    'hset_set_not_object' => w.svcHsetSetNotObject,
    'hset_soul_alone' => w.svcHsetSoulAlone,
    'hset_levels_not_object' => w.svcHsetLevelsNotObject,
    'hset_level_range' => w.svcHsetLevelRange(argText(args, 'key')),
    'hset_no_dir' => w.svcHsetNoDir,
    'hset_models_alone' => w.svcHsetModelsAlone,
    'hset_rows_not_list' => w.svcHsetRowsNotList,
    'hset_uses_not_text' => w.svcHsetUsesNotText,
    'hset_flag_not_bool' => w.svcHsetFlagNotBool(argText(args, 'key')),
    'hset_scope_alone' => w.svcHsetScopeAlone,
    'hset_scope_not_text' => w.svcHsetScopeNotText,
    'hset_program_rule' => w.svcHsetProgramRule,
    'hset_tool_program_rule' => w.svcHsetToolProgramRule,
    'hset_dir_not_full' => w.svcHsetDirNotFull,
    'hset_name_rule' => w.svcHsetNameRule(argText(args, 'max')),
    'hset_since_required' => w.svcHsetSinceRequired,
    'hset_mkdir_failed' => w.svcHsetMkdirFailed(argText(args, 'error')),
    'hset_file_changed' => w.svcHsetFileChanged(argText(args, 'file')),
    'hset_no_component' => w.svcHsetNoComponent,
    // host_get.maze.awake (rust/service/src/host/maze/decide.rs awake_why, settings.rs)
    'maze_awake_load' => w.svcMazeAwakeLoad(argInt(args, 'n')),
    'maze_awake_sub' => w.svcMazeAwakeSub(argInt(args, 'pct')),
    'maze_awake_quota' => w.svcMazeAwakeQuota,
    'maze_awake_terms' => w.svcMazeAwakeTerms(argInt(args, 'n')),
    'maze_awake_center' => w.svcMazeAwakeCenter,
    _ => null,
  };
