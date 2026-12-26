# rApp shell integration for fish, sourced by `fish -C` after the user's config. At each prompt it reports the
# directory and the virtual environments (OSC 7502 state, only when they changed) and marks the prompt
# (OSC 133;A, with rapp=1 when the line is a new and empty one); before each command it reports the command line
# (OSC 7502 run).
# Written by rapp-term; changes here are overwritten.
function _rapp_b64
    printf %s "$argv[1]" | base64 | tr -d '\n'
end

function _rapp_prompt --on-event fish_prompt
    begin
        set -l now "$PWD"\n"$VIRTUAL_ENV"\n"$CONDA_PREFIX"\n"$CONDA_DEFAULT_ENV"
        if test "$now" != "$_rapp_last"
            set -g _rapp_last "$now"
            set -l s state
            if test -n "$PWD"
                set s "$s;cwd="(_rapp_b64 "$PWD")
            end
            if test -n "$VIRTUAL_ENV"
                set s "$s;venv="(_rapp_b64 "$VIRTUAL_ENV")
            end
            if test -n "$CONDA_PREFIX"
                set s "$s;conda="(_rapp_b64 "$CONDA_PREFIX")
            end
            if test -n "$CONDA_DEFAULT_ENV"
                set s "$s;conda_name="(_rapp_b64 "$CONDA_DEFAULT_ENV")
            end
            printf '\e]7502;%s\a' "$s"
        end
        # The event comes once for each new line, not when the prompt is drawn again; a command can have put text in
        # that line (`commandline`).
        if commandline | string length -q
            printf '\e]133;A\a'
        else
            printf '\e]133;A;rapp=1\a'
        end
    end 2>/dev/null
end

# fish keeps a line with a leading space out of the history; that is how secrets are typed, so it is never reported.
function _rapp_preexec --on-event fish_preexec
    string match -qr -- '^\s' "$argv[1]"; and return
    begin
        printf '\e]7502;run;%s\a' (_rapp_b64 "$argv[1]")
    end 2>/dev/null
end

# The environment of the terminal this one restores: conda first, then the venv (often made on conda's python).
if test -n "$RAPP_RESTORE_CONDA"
    if test -d "$RAPP_RESTORE_CONDA"; and type -q conda
        conda activate "$RAPP_RESTORE_CONDA"
    else
        echo "rApp：上次的环境 $RAPP_RESTORE_CONDA 已不在，没有激活"
    end
end
if test -n "$RAPP_RESTORE_VENV"
    if test -r "$RAPP_RESTORE_VENV/bin/activate.fish"
        source "$RAPP_RESTORE_VENV/bin/activate.fish"
    else
        echo "rApp：上次的环境 $RAPP_RESTORE_VENV 已不在，没有激活"
    end
end
set -q RAPP_RESTORE_CONDA; and set -e RAPP_RESTORE_CONDA
set -q RAPP_RESTORE_VENV; and set -e RAPP_RESTORE_VENV

# rApp's default model (model tier spec §3): `claude`, `codex` and `agy` started for a session with no model of the
# person's own get the default of rApp's table, said in one line first, so that a model the CLI kept from its last session
# is not taken up unnoticed. A subcommand, --help or --version, or a model named: the command as it is. rapp-term gives
# the defaults (RAPP_AI_<CLI>, with _SAY, _PICK, _SUBS, _SETS, _ENV, _ON and _STOP beside it); without them nothing
# changes. A provider or model the person picked in the environment (_ENV: set at all, _ON: set true) counts as a model named.

# Whether the arguments after the variable's name are the person's own choice, to be run as they are.
function _rapp_ai_own
    set -l v $argv[1]
    set -l args $argv[2..-1]
    set -l pv {$v}_PICK
    set -l sv {$v}_SUBS
    set -l cv {$v}_SETS
    set -l pick (string split -n ' ' -- "$$pv")
    set -l subs (string split -n ' ' -- "$$sv")
    set -l sets (string split -n ' ' -- "$$cv")
    # A provider or model picked in the environment, read now: it may have been set after the shell started.
    set -l ev {$v}_ENV
    set -l ov {$v}_ON
    for n in (string split -n ' ' -- "$$ev")
        test -n "$$n"; and return 0
    end
    for n in (string split -n ' ' -- "$$ov")
        set -l x (string lower -- "$$n" | string trim)
        contains -- "$x" 1 true yes on; and return 0
    end
    if set -q args[1]; and contains -- $args[1] $subs
        return 0
    end
    set -l prev
    for a in $args
        test "$a" = --; and return 1
        contains -- $a -h --help -v -V --version; and return 0
        contains -- $a $pick; and return 0
        contains -- (string split -m 1 = -- $a)[1] $pick; and return 0
        # -mVALUE, for a flag of one letter.
        for p in $pick
            if test (string length -- $p) -eq 2; and string match -q -- "$p?*" $a
                return 0
            end
        end
        set -l rest
        contains -- "$prev" -c --config; and set rest $a
        string match -q -- '--config=*' $a; and set rest (string replace -- --config= '' $a)
        string match -q -r -- '^-c.' $a; and set rest (string sub -s 3 -- $a)
        set rest (string replace -a ' ' '' -- "$rest")
        for s in $sets
            if test -n "$rest"; and string match -q -- "$s=*" $rest
                return 0
            end
        end
        set prev $a
    end
    return 1
end

# Whether the CLI named first (with the rest of the arguments) is signed in, asked of rapp-term, which takes 2 s at most: 10 no, 11 it
# cannot tell, anything else go on. A CLI that is not signed in starts as typed: its sign-in page comes first.
function _rapp_ai_login
    test -n "$RAPP_AI_CHECK"; or return 0
    $RAPP_AI_CHECK ai-login $argv </dev/null >/dev/null 2>&1
end

# rApp's line about this device's Host (reliability step 1 §10): an AI tool started for a session gets RAPP_AI_HINT the
# way it takes one (the variable named first: 'arg <flag>' or 'config <key>'; _SUBS beside it, its subcommands), unless
# the person wrote that flag or key. --help, --version or a subcommand: nothing. Prints the words to add, one a line.
function _rapp_ai_hint
    set -l hv $argv[1]
    set -l args $argv[2..-1]
    test -n "$RAPP_AI_HINT"; or return 0
    set -q $hv; or return 0
    set -l how (string split -m 1 ' ' -- "$$hv")
    test (count $how) -eq 2; or return 0
    set -l kind $how[1]
    set -l name $how[2]
    set -l sv {$hv}_SUBS
    set -l subs
    set -q $sv; and set subs (string split -n ' ' -- "$$sv")
    if set -q args[1]; and contains -- $args[1] $subs
        return 0
    end
    set -l prev
    for a in $args
        test "$a" = --; and break
        contains -- $a -h --help -v -V --version; and return 0
        if test "$kind" = arg
            test "$a" = "$name"; and return 0
            string match -q -- "$name=*" $a; and return 0
        else
            set -l rest
            contains -- "$prev" -c --config; and set rest $a
            string match -q -- '--config=*' $a; and set rest (string replace -- --config= '' $a)
            string match -q -r -- '^-c.' $a; and set rest (string sub -s 3 -- $a)
            set rest (string replace -a ' ' '' -- "$rest")
            test -n "$rest"; and string match -q -- "$name=*" $rest; and return 0
        end
        set prev $a
    end
    if test "$kind" = arg
        printf '%s\n' $name "$RAPP_AI_HINT"
    else
        printf '%s\n' -c "$name=$RAPP_AI_HINT"
    end
end

# A tool of the person's own rows (RAPP_AI_HINT_TOOLS): only the line.
function _rapp_ai_plain
    set -l cli $argv[1]
    set -l h (_rapp_ai_hint $argv[2] $argv[3..-1])
    command $cli $h $argv[3..-1]
end

# Runs the CLI (its defaults in the variable named second) with the rest of the arguments. When this computer cannot use
# the default (_STOP), it says why and does not start it.
function _rapp_ai
    set -l cli $argv[1]
    set -l v $argv[2]
    set -l rest $argv[3..-1]
    set -l d (string split -n ' ' -- "$$v")
    set -l sv {$v}_STOP
    set -l yv {$v}_SAY
    set -l in 0
    set -l h (_rapp_ai_hint {$v}_HINT $rest)
    # Opened by another terminal: nobody is here to sign in, so it says so and waits for the person (OSC 7502 need).
    if test -n "$RAPP_AI_CREW"
        _rapp_ai_login $cli $rest; or set in $status
        if test "$in" = 10
            set -l why "$cli login"
            test $cli = claude; and set why 'claude auth login'
            set why "$cli 还没登录，没有启动。先在这台电脑上运行 $why，登录好了再开"
            echo "rApp：$why" >&2
            begin
                printf '\e]7502;need;%s\a' (_rapp_b64 "$why") >/dev/tty
            end 2>/dev/null
            return 1
        end
    end
    if test -z "$d"; or _rapp_ai_own $v $rest
        command $cli $h $rest
        return
    end
    if test -z "$RAPP_AI_CREW"
        _rapp_ai_login $cli $rest; or set in $status
    end
    if test "$in" = 10
        echo "rApp：$cli 还没登录，先登录；登录后下次再用 $$yv" >&2
        command $cli $h $rest
        return
    end
    if test -n "$$sv"
        echo "rApp：$$sv" >&2
        # The terminal waits for the person until the next command (OSC 7502 need), whatever the output goes to.
        begin
            printf '\e]7502;need;%s\a' (_rapp_b64 "$$sv") >/dev/tty
        end 2>/dev/null
        return 1
    end
    if test "$in" = 11
        echo "rApp：没查出 $cli 登录了没有，这次照原样启动，没有指定模型" >&2
        command $cli $h $rest
        return
    end
    echo "rApp：这次用 $$yv（默认）" >&2
    # fish never globs a variable's words.
    command $cli $d $h $rest
end

# After the user's config: a function of the user's own of the same name stays.
for _rapp_c in claude codex agy
    set -l _rapp_v RAPP_AI_(string upper $_rapp_c)
    set -l _rapp_hv {$_rapp_v}_HINT
    if test -n "$$_rapp_v$$_rapp_hv"; and not functions -q $_rapp_c
        function $_rapp_c --inherit-variable _rapp_c --inherit-variable _rapp_v
            _rapp_ai $_rapp_c $_rapp_v $argv
        end
    end
end
set -q _rapp_c; and set -e _rapp_c
for _rapp_t in (string split -n ' ' -- "$RAPP_AI_HINT_TOOLS")
    set -l _rapp_n (string split -m 1 : -- $_rapp_t)[1]
    set -l _rapp_hv (string split -m 1 : -- $_rapp_t)[2]
    string match -qr '^[A-Za-z0-9_][A-Za-z0-9_-]*$' -- "$_rapp_n"; or continue
    string match -qr '^[A-Z0-9_]+$' -- "$_rapp_hv"; or continue
    functions -q $_rapp_n; and continue
    function $_rapp_n --inherit-variable _rapp_n --inherit-variable _rapp_hv
        _rapp_ai_plain $_rapp_n $_rapp_hv $argv
    end
end
set -q _rapp_t; and set -e _rapp_t
