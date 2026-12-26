# rApp shell integration for bash 3.2 and later. rapp-term starts bash as `bash --init-file <this file> -i`, so bash
# reads this instead of ~/.bashrc; this reads the user's files the way bash would have (the login files when
# RAPP_BASH_LOGIN=1, else ~/.bashrc). At each prompt it reports the directory and the virtual environments
# (OSC 7502 state, only when they changed) and marks the prompt (OSC 133;A, with rapp=1 when the line is a new and
# empty one); before each command line it reports the line (OSC 7502 run), unless a DEBUG trap is already set (then it
# reports no commands, and says so in each state report: norun).
# Written by rapp-term; changes here are overwritten.
if [ "${RAPP_BASH_LOGIN-}" = 1 ]; then
  unset RAPP_BASH_LOGIN
  if [ -r /etc/profile ]; then . /etc/profile; fi
  if [ -r ~/.bash_profile ]; then . ~/.bash_profile
  elif [ -r ~/.bash_login ]; then . ~/.bash_login
  elif [ -r ~/.profile ]; then . ~/.profile
  fi
else
  unset RAPP_BASH_LOGIN
  if [ -r ~/.bashrc ]; then . ~/.bashrc; fi
fi

_rapp_b64() { printf %s "$1" | base64 | tr -d '\n'; }

_rapp_state() {
  local now="$PWD"$'\n'"${VIRTUAL_ENV-}"$'\n'"${CONDA_PREFIX-}"$'\n'"${CONDA_DEFAULT_ENV-}"
  if [ "$now" != "${_rapp_last-}" ]; then
    _rapp_last=$now
    local s=state
    if [ -n "$PWD" ]; then s="$s;cwd=$(_rapp_b64 "$PWD")"; fi
    if [ -n "${VIRTUAL_ENV-}" ]; then s="$s;venv=$(_rapp_b64 "$VIRTUAL_ENV")"; fi
    if [ -n "${CONDA_PREFIX-}" ]; then s="$s;conda=$(_rapp_b64 "$CONDA_PREFIX")"; fi
    if [ -n "${CONDA_DEFAULT_ENV-}" ]; then s="$s;conda_name=$(_rapp_b64 "$CONDA_DEFAULT_ENV")"; fi
    if [ -n "${_rapp_norun-}" ]; then s="$s;norun=$(_rapp_b64 1)"; fi
    printf '\033]7502;%s\007' "$s"
  fi
}

# The newest history entry: its number in _rapp_hnum, its text in _rapp_hline.
_rapp_hist() {
  local h
  h=$(HISTTIMEFORMAT= builtin history 1)
  h=${h#"${h%%[![:space:]]*}"}
  _rapp_hnum=${h%%[!0-9]*}
  h=${h#"$_rapp_hnum"}
  h=${h#[* ]}
  _rapp_hline=${h# }
}

# First in PROMPT_COMMAND: keeps $? for the user's prompt commands, and tells the DEBUG trap a prompt is coming.
_rapp_pre() { return $?; }

# Last in PROMPT_COMMAND.
_rapp_prompt() {
  local ret=$?
  {
    if [ -z "${_rapp_hinit-}" ]; then
      _rapp_hinit=1
      _rapp_hist
    fi
    _rapp_state
    # READLINE_LINE is set only inside a key's own command (bind -x): the line being edited is still there.
    if [ -z "${READLINE_LINE+x}" ]; then printf '\033]133;A;rapp=1\007'; else printf '\033]133;A\007'; fi
  } 2>/dev/null
  _rapp_ready=1
  return $ret
}

# The DEBUG trap: runs before every simple command, reports only the first one after a prompt. A line that did not
# reach the history is not reported when the user keeps lines out on purpose (HISTCONTROL ignorespace/ignoreboth,
# HISTIGNORE): a line with a leading space is how secrets are typed, and it cannot be told from a skipped duplicate.
# Otherwise (ignoredups alone, history off) it is reported by its first simple command.
_rapp_debug() {
  if [ -z "${_rapp_ready-}" ] || [ -n "${COMP_LINE-}" ]; then return 0; fi
  _rapp_ready=
  if [ "$BASH_COMMAND" = _rapp_pre ]; then return 0; fi
  {
    local c= n=${_rapp_hnum-}
    if [[ -o history ]]; then
      _rapp_hist
      if [ -n "$_rapp_hnum" ] && [ "$_rapp_hnum" != "$n" ]; then
        c=$_rapp_hline
      else
        case ":${HISTCONTROL-}:" in *:ignorespace:*|*:ignoreboth:*) return 0 ;; esac
        if [ -n "${HISTIGNORE-}" ]; then return 0; fi
      fi
    fi
    if [ -z "$c" ]; then c=$BASH_COMMAND; fi
    printf '\033]7502;run;%s\007' "$(_rapp_b64 "$c")"
  } 2>/dev/null
  return 0
}

# The environment of the terminal this one restores: conda first, then the venv (often made on conda's python).
if [ -n "${RAPP_RESTORE_CONDA-}" ]; then
  if [ -d "$RAPP_RESTORE_CONDA" ] && type conda >/dev/null 2>&1; then
    conda activate "$RAPP_RESTORE_CONDA"
  else
    printf '%s\n' "rApp：上次的环境 $RAPP_RESTORE_CONDA 已不在，没有激活"
  fi
fi
if [ -n "${RAPP_RESTORE_VENV-}" ]; then
  if [ -r "$RAPP_RESTORE_VENV/bin/activate" ]; then
    . "$RAPP_RESTORE_VENV/bin/activate"
  else
    printf '%s\n' "rApp：上次的环境 $RAPP_RESTORE_VENV 已不在，没有激活"
  fi
fi
unset RAPP_RESTORE_CONDA RAPP_RESTORE_VENV

# rApp's default model (model tier spec §3): `claude`, `codex` and `agy` started for a session with no model of the
# person's own get the default of rApp's table, said in one line first, so that a model the CLI kept from its last session
# is not taken up unnoticed. A subcommand, --help or --version, or a model named: the command as it is. rapp-term gives
# the defaults (RAPP_AI_<CLI>, with _SAY, _PICK, _SUBS, _SETS, _ENV, _ON and _STOP beside it); without them nothing
# changes. A provider or model the person picked in the environment (_ENV: set at all, _ON: set true) counts as a model named.

# Whether the arguments after the variable's name are the person's own choice, to be run as they are.
_rapp_ai_own() {
  local v=$1; shift
  local pv=${v}_PICK sv=${v}_SUBS cv=${v}_SETS
  local pick=" ${!pv-} " subs=" ${!sv-} "
  # A provider or model picked in the environment, read now: it may have been set after the shell started.
  local ev=${v}_ENV ov=${v}_ON n
  for n in ${!ev-}; do
    [ -n "${!n-}" ] && return 0
  done
  for n in ${!ov-}; do
    case ${!n-} in 1|[Tt][Rr][Uu][Ee]|[Yy][Ee][Ss]|[Oo][Nn]) return 0 ;; esac
  done
  if [ $# -gt 0 ]; then
    case $subs in *" $1 "*) return 0 ;; esac
  fi
  local a p s rest prev=
  for a in "$@"; do
    case $a in
      --) return 1 ;;
      -h|--help|-v|-V|--version) return 0 ;;
    esac
    case $pick in *" $a "*|*" ${a%%=*} "*) [ -n "$a" ] && return 0 ;; esac
    # -mVALUE, for a flag of one letter.
    for p in ${!pv-}; do
      case $p in -?) case $a in "$p"?*) return 0 ;; esac ;; esac
    done
    rest=
    case $prev in -c|--config) rest=$a ;; esac
    case $a in --config=*) rest=${a#--config=} ;; -c?*) rest=${a#-c} ;; esac
    rest=${rest// /}
    if [ -n "$rest" ]; then
      for s in ${!cv-}; do
        case $rest in "$s="*) return 0 ;; esac
      done
    fi
    prev=$a
  done
  return 1
}

# Whether the CLI $1 (with the rest of the arguments) is signed in, asked of rapp-term, which takes 2 s at most: 10 no, 11 it
# cannot tell, anything else go on. A CLI that is not signed in starts as typed: its sign-in page comes first.
_rapp_ai_login() {
  [ -n "${RAPP_AI_CHECK-}" ] || return 0
  "$RAPP_AI_CHECK" ai-login "$@" </dev/null >/dev/null 2>&1
}

# rApp's line about this device's Host (reliability step 1 §10): an AI tool started for a session gets RAPP_AI_HINT the
# way it takes one (the variable named first: 'arg <flag>' or 'config <key>'; _SUBS beside it, its subcommands), unless
# the person wrote that flag or key. --help, --version or a subcommand: nothing. Leaves the words to add in _rapp_h.
_rapp_ai_hint() {
  _rapp_h=()
  local hv=$1; shift
  [ -n "${RAPP_AI_HINT-}" ] || return 0
  local how=${!hv-}
  [ -n "$how" ] || return 0
  local kind=${how%% *} name=${how#* } sv=${hv}_SUBS
  local subs=" ${!sv-} "
  if [ $# -gt 0 ]; then
    case $subs in *" $1 "*) return 0 ;; esac
  fi
  local a rest prev=
  for a in "$@"; do
    case $a in
      --) break ;;
      -h|--help|-v|-V|--version) return 0 ;;
    esac
    if [ "$kind" = arg ]; then
      case $a in "$name"|"$name="*) return 0 ;; esac
    else
      rest=
      case $prev in -c|--config) rest=$a ;; esac
      case $a in --config=*) rest=${a#--config=} ;; -c?*) rest=${a#-c} ;; esac
      rest=${rest// /}
      case $rest in "$name="*) return 0 ;; esac
    fi
    prev=$a
  done
  if [ "$kind" = arg ]; then
    _rapp_h=("$name" "$RAPP_AI_HINT")
  else
    _rapp_h=(-c "$name=$RAPP_AI_HINT")
  fi
}

# A tool of the person's own rows (RAPP_AI_HINT_TOOLS): only the line.
_rapp_ai_plain() {
  local cli=$1 hv=$2; shift 2
  _rapp_ai_hint "$hv" "$@"
  command "$cli" ${_rapp_h[@]+"${_rapp_h[@]}"} "$@"
}

# Runs the CLI $1 (its defaults in the variable $2) with the rest of the arguments. When this computer cannot use the
# default (_STOP), it says why and does not start it.
_rapp_ai() {
  local cli=$1 v=$2; shift 2
  local d=${!v-} sv=${v}_STOP yv=${v}_SAY
  local in=0 why
  local -a h
  _rapp_ai_hint "${v}_HINT" "$@"
  h=(${_rapp_h[@]+"${_rapp_h[@]}"})
  # Opened by another terminal: nobody is here to sign in, so it says so and waits for the person (OSC 7502 need).
  if [ -n "${RAPP_AI_CREW-}" ]; then
    _rapp_ai_login "$cli" "$@" || in=$?
    if [ "$in" = 10 ]; then
      case $cli in (claude) why='claude auth login' ;; (*) why="$cli login" ;; esac
      why="$cli 还没登录，没有启动。先在这台电脑上运行 ${why}，登录好了再开"
      printf '%s\n' "rApp：$why" >&2
      { printf '\033]7502;need;%s\007' "$(_rapp_b64 "$why")" >/dev/tty; } 2>/dev/null
      return 1
    fi
  fi
  if [ -z "$d" ] || _rapp_ai_own "$v" "$@"; then
    command "$cli" ${h[@]+"${h[@]}"} "$@"
    return
  fi
  if [ -z "${RAPP_AI_CREW-}" ]; then _rapp_ai_login "$cli" "$@" || in=$?; fi
  if [ "$in" = 10 ]; then
    printf '%s\n' "rApp：$cli 还没登录，先登录；登录后下次再用 ${!yv-}" >&2
    command "$cli" ${h[@]+"${h[@]}"} "$@"
    return
  fi
  if [ -n "${!sv-}" ]; then
    printf '%s\n' "rApp：${!sv}" >&2
    # The terminal waits for the person until the next command (OSC 7502 need), whatever the output goes to.
    { printf '\033]7502;need;%s\007' "$(_rapp_b64 "${!sv}")" >/dev/tty; } 2>/dev/null
    return 1
  fi
  if [ "$in" = 11 ]; then
    printf '%s\n' "rApp：没查出 $cli 登录了没有，这次照原样启动，没有指定模型" >&2
    command "$cli" ${h[@]+"${h[@]}"} "$@"
    return
  fi
  printf '%s\n' "rApp：这次用 ${!yv-}（默认）" >&2
  # Split at spaces into words that are never globbed.
  local -a da
  IFS=' ' read -ra da <<< "$d"
  command "$cli" "${da[@]}" ${h[@]+"${h[@]}"} "$@"
}

# After the user's files: a function of the user's own of the same name stays.
if [ -n "${RAPP_AI_CLAUDE-}${RAPP_AI_CLAUDE_HINT-}" ] && ! declare -F claude >/dev/null; then
  function claude { _rapp_ai claude RAPP_AI_CLAUDE "$@"; }
fi
if [ -n "${RAPP_AI_CODEX-}${RAPP_AI_CODEX_HINT-}" ] && ! declare -F codex >/dev/null; then
  function codex { _rapp_ai codex RAPP_AI_CODEX "$@"; }
fi
if [ -n "${RAPP_AI_AGY-}${RAPP_AI_AGY_HINT-}" ] && ! declare -F agy >/dev/null; then
  function agy { _rapp_ai agy RAPP_AI_AGY "$@"; }
fi
for _rapp_t in ${RAPP_AI_HINT_TOOLS-}; do
  _rapp_n=${_rapp_t%%:*}
  _rapp_hv=${_rapp_t#*:}
  case $_rapp_n in ''|-*|*[!A-Za-z0-9_-]*) continue ;; esac
  case $_rapp_hv in ''|*[!A-Z0-9_]*) continue ;; esac
  declare -F "$_rapp_n" >/dev/null && continue
  eval "function $_rapp_n { _rapp_ai_plain $_rapp_n $_rapp_hv \"\$@\"; }"
done
unset _rapp_t _rapp_n _rapp_hv

# Beside the user's own prompt commands, never instead of them. bash 5.1 runs every element of an array.
if [ "${#PROMPT_COMMAND[@]}" -gt 1 ] && { [ "${BASH_VERSINFO[0]}" -gt 5 ] || { [ "${BASH_VERSINFO[0]}" -eq 5 ] && [ "${BASH_VERSINFO[1]}" -ge 1 ]; }; }; then
  PROMPT_COMMAND=(_rapp_pre "${PROMPT_COMMAND[@]}" _rapp_prompt)
else
  PROMPT_COMMAND="_rapp_pre"$'\n'"${PROMPT_COMMAND-}"$'\n'"_rapp_prompt"
fi
# "$_" as the last word keeps $_ for the user's command.
if [ -z "$(trap -p DEBUG)" ]; then
  trap '_rapp_debug "$_"' DEBUG
else
  _rapp_norun=1
fi
