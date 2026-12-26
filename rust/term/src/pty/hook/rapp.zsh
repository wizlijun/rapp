# rApp shell integration for zsh, loaded by rapp's .zshenv. At each prompt it reports the directory and the virtual
# environments (OSC 7502 state, only when they changed) and marks the prompt (OSC 133;A, with rapp=1 when the line
# is a new and empty one); before each command it reports the command line (OSC 7502 run). The hooks go in at the
# first prompt, after the user's .zshrc.
# Written by rapp-term; changes here are overwritten.
autoload -Uz add-zsh-hook

_rapp_b64() { printf %s "$1" | base64 | tr -d '\n' }

# Whether the line about to be edited is a new one with nothing in it. Not inside a widget: some run the precmd hooks
# to draw the prompt again. Nor when zsh has text waiting for it (print -z, push-line, HIST_VERIFY): read -z takes it
# out, print -z puts it back. Put back even when empty: that can be a line held back (push-line), with more behind it;
# with nothing waiting it only starts the new line empty, as it would be.
_rapp_new_line() {
  if builtin zle; then return 1; fi
  local REPLY
  # It never finds its delimiter, and says so.
  IFS= builtin read -rzd '' || :
  builtin print -rz -- "$REPLY"
  [[ -z "$REPLY" ]]
}

_rapp_prompt() {
  emulate -L zsh
  {
    local now="$PWD"$'\0'"${VIRTUAL_ENV-}"$'\0'"${CONDA_PREFIX-}"$'\0'"${CONDA_DEFAULT_ENV-}"
    if [[ "$now" != "${_rapp_last-}" ]]; then
      typeset -g _rapp_last="$now"
      local s=state
      if [[ -n "$PWD" ]]; then s+=";cwd=$(_rapp_b64 "$PWD")"; fi
      if [[ -n "${VIRTUAL_ENV-}" ]]; then s+=";venv=$(_rapp_b64 "$VIRTUAL_ENV")"; fi
      if [[ -n "${CONDA_PREFIX-}" ]]; then s+=";conda=$(_rapp_b64 "$CONDA_PREFIX")"; fi
      if [[ -n "${CONDA_DEFAULT_ENV-}" ]]; then s+=";conda_name=$(_rapp_b64 "$CONDA_DEFAULT_ENV")"; fi
      printf '\033]7502;%s\007' "$s"
    fi
    if _rapp_new_line; then printf '\033]133;A;rapp=1\007'; else printf '\033]133;A\007'; fi
  } 2>/dev/null
}

_rapp_precmd() {
  local ret=$?
  _rapp_prompt
  return $ret
}

# A line kept out of the history by its leading space (HIST_IGNORE_SPACE) is how secrets are typed: never reported.
_rapp_preexec() {
  if [[ -o HIST_IGNORE_SPACE && "$1" == [[:space:]]* ]]; then return 0; fi
  emulate -L zsh
  { printf '\033]7502;run;%s\007' "$(_rapp_b64 "$1")" } 2>/dev/null
}

# The environment of the terminal this one restores: conda first, then the venv (often made on conda's python).
_rapp_restore() {
  if [[ -n "${RAPP_RESTORE_CONDA-}" ]]; then
    if [[ -d "$RAPP_RESTORE_CONDA" ]] && (( $+commands[conda] || $+functions[conda] )); then
      conda activate "$RAPP_RESTORE_CONDA"
    else
      print -r -- "rApp：上次的环境 $RAPP_RESTORE_CONDA 已不在，没有激活"
    fi
  fi
  if [[ -n "${RAPP_RESTORE_VENV-}" ]]; then
    if [[ -r "$RAPP_RESTORE_VENV/bin/activate" ]]; then
      source "$RAPP_RESTORE_VENV/bin/activate"
    else
      print -r -- "rApp：上次的环境 $RAPP_RESTORE_VENV 已不在，没有激活"
    fi
  fi
  unset RAPP_RESTORE_CONDA RAPP_RESTORE_VENV
}

# rApp's default model (model tier spec §3): `claude`, `codex` and `agy` started for a session with no model of the
# person's own get the default of rApp's table, said in one line first, so that a model the CLI kept from its last session
# is not taken up unnoticed. A subcommand, --help or --version, or a model named: the command as it is. rapp-term gives
# the defaults (RAPP_AI_<CLI>, with _SAY, _PICK, _SUBS, _SETS, _ENV, _ON and _STOP beside it); without them nothing
# changes. A provider or model the person picked in the environment (_ENV: set at all, _ON: set true) counts as a model named.

# Whether the arguments after the variable's name are the person's own choice, to be run as they are.
_rapp_ai_own() {
  emulate -L zsh
  local v=$1; shift
  local pv=${v}_PICK sv=${v}_SUBS cv=${v}_SETS
  local -a pick subs sets
  pick=(${=${(P)pv}}) subs=(${=${(P)sv}}) sets=(${=${(P)cv}})
  # A provider or model picked in the environment, read now: it may have been set after the shell started.
  local ev=${v}_ENV ov=${v}_ON n
  for n in ${=${(P)ev}}; do [[ -n ${(P)n} ]] && return 0; done
  for n in ${=${(P)ov}}; do [[ ${(L)${${(P)n}//[[:space:]]/}} == (1|true|yes|on) ]] && return 0; done
  if (( $# )) && (( ${subs[(Ie)$1]} )); then return 0; fi
  local a p s rest prev=
  for a in "$@"; do
    [[ $a == -- ]] && return 1
    case $a in (-h|--help|-v|-V|--version) return 0 ;; esac
    if (( ${pick[(Ie)$a]} || ${pick[(Ie)${a%%=*}]} )); then return 0; fi
    # -mVALUE, for a flag of one letter.
    for p in $pick; do
      if (( ${#p} == 2 )) && [[ $a == ${p}?* ]]; then return 0; fi
    done
    rest=
    [[ $prev == (-c|--config) ]] && rest=$a
    [[ $a == --config=* ]] && rest=${a#--config=}
    [[ $a == -c?* ]] && rest=${a#-c}
    rest=${rest// /}
    for s in $sets; do
      if [[ -n $rest && $rest == ${s}=* ]]; then return 0; fi
    done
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
  emulate -L zsh
  _rapp_h=()
  local hv=$1; shift
  [[ -n ${RAPP_AI_HINT-} ]] || return 0
  local how=${(P)hv}
  [[ -n $how ]] || return 0
  local kind=${how%% *} name=${how#* } sv=${hv}_SUBS
  local -a subs
  subs=(${=${(P)sv}})
  if (( $# )) && (( ${subs[(Ie)$1]} )); then return 0; fi
  local a rest prev=
  for a in "$@"; do
    [[ $a == -- ]] && break
    case $a in (-h|--help|-v|-V|--version) return 0 ;; esac
    if [[ $kind == arg ]]; then
      [[ $a == $name || $a == ${name}=* ]] && return 0
    else
      rest=
      [[ $prev == (-c|--config) ]] && rest=$a
      [[ $a == --config=* ]] && rest=${a#--config=}
      [[ $a == -c?* ]] && rest=${a#-c}
      rest=${rest// /}
      [[ -n $rest && $rest == ${name}=* ]] && return 0
    fi
    prev=$a
  done
  if [[ $kind == arg ]]; then
    _rapp_h=($name "$RAPP_AI_HINT")
  else
    _rapp_h=(-c "${name}=$RAPP_AI_HINT")
  fi
}

# A tool of the person's own rows (RAPP_AI_HINT_TOOLS): only the line.
_rapp_ai_plain() {
  local cli=$1 hv=$2; shift 2
  _rapp_ai_hint $hv "$@"
  command $cli "${_rapp_h[@]}" "$@"
}

# Runs the CLI $1 (its defaults in the variable $2) with the rest of the arguments. When this computer cannot use the
# default (_STOP), it says why and does not start it.
_rapp_ai() {
  emulate -L zsh
  local cli=$1 v=$2; shift 2
  local d=${(P)v} sv=${v}_STOP yv=${v}_SAY
  local in=0 why
  local -a h
  _rapp_ai_hint ${v}_HINT "$@"
  h=("${_rapp_h[@]}")
  # Opened by another terminal: nobody is here to sign in, so it says so and waits for the person (OSC 7502 need).
  if [ -n "${RAPP_AI_CREW-}" ]; then
    _rapp_ai_login "$cli" "$@" || in=$?
    if [ "$in" = 10 ]; then
      case $cli in (claude) why='claude auth login' ;; (*) why="$cli login" ;; esac
      why="$cli 还没登录，没有启动。先在这台电脑上运行 ${why}，登录好了再开"
      print -ru2 -- "rApp：$why"
      { printf '\033]7502;need;%s\007' "$(_rapp_b64 "$why")" >/dev/tty } 2>/dev/null
      return 1
    fi
  fi
  if [[ -z $d ]] || _rapp_ai_own $v "$@"; then
    command $cli "${h[@]}" "$@"
    return
  fi
  if [ -z "${RAPP_AI_CREW-}" ]; then _rapp_ai_login "$cli" "$@" || in=$?; fi
  if [ "$in" = 10 ]; then
    print -ru2 -- "rApp：$cli 还没登录，先登录；登录后下次再用 ${(P)yv}"
    command $cli "${h[@]}" "$@"
    return
  fi
  if [[ -n ${(P)sv} ]]; then
    print -ru2 -- "rApp：${(P)sv}"
    # The terminal waits for the person until the next command (OSC 7502 need), whatever the output goes to.
    { printf '\033]7502;need;%s\007' "$(_rapp_b64 "${(P)sv}")" >/dev/tty } 2>/dev/null
    return 1
  fi
  if [ "$in" = 11 ]; then
    print -ru2 -- "rApp：没查出 $cli 登录了没有，这次照原样启动，没有指定模型"
    command $cli "${h[@]}" "$@"
    return
  fi
  print -ru2 -- "rApp：这次用 ${(P)yv}（默认）"
  # Split at spaces, never globbed: emulate -L zsh has GLOB_SUBST off.
  command $cli ${=d} "${h[@]}" "$@"
}

# The functions, at the first prompt: a function of the user's own of the same name stays.
_rapp_ai_define() {
  if [[ -n "${RAPP_AI_CLAUDE-}${RAPP_AI_CLAUDE_HINT-}" ]] && (( ! $+functions[claude] )); then
    function claude { _rapp_ai claude RAPP_AI_CLAUDE "$@" }
  fi
  if [[ -n "${RAPP_AI_CODEX-}${RAPP_AI_CODEX_HINT-}" ]] && (( ! $+functions[codex] )); then
    function codex { _rapp_ai codex RAPP_AI_CODEX "$@" }
  fi
  if [[ -n "${RAPP_AI_AGY-}${RAPP_AI_AGY_HINT-}" ]] && (( ! $+functions[agy] )); then
    function agy { _rapp_ai agy RAPP_AI_AGY "$@" }
  fi
  local t n hv
  for t in ${=RAPP_AI_HINT_TOOLS-}; do
    n=${t%%:*}
    hv=${t#*:}
    [[ $n =~ '^[A-Za-z0-9_][A-Za-z0-9_-]*$' ]] || continue
    [[ $hv =~ '^[A-Z0-9_]+$' ]] || continue
    (( $+functions[$n] )) && continue
    functions[$n]="_rapp_ai_plain $n $hv \"\$@\""
  done
}

# Once, at the first prompt: zsh copies the hook list before running it, so this one also reports the first prompt.
_rapp_init() {
  local ret=$?
  { add-zsh-hook -d precmd _rapp_init } 2>/dev/null
  _rapp_restore
  _rapp_ai_define
  {
    add-zsh-hook precmd _rapp_precmd
    add-zsh-hook preexec _rapp_preexec
  } 2>/dev/null
  _rapp_prompt
  return $ret
}

add-zsh-hook precmd _rapp_init
