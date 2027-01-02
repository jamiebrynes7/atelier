#!/bin/sh
cd "$(dirname "$0")/.." || exit 70
state=$PWD
echo "$1 $2 $3" >> calls
command="$1"
case $1 in workspace | provider | plugin | agent) command="$1-$2" ;; esac
refuse() {
    echo "{\"error\":{\"code\":\"$1\",\"message\":\"$2\"}}" >&2
    exit 1
}
answer() {
    [ -f "garbled-after-$command" ] && echo "what?" && exit 0
    echo "$1"
    exit 0
}
replace() {
    cat > "new-$$"
    mv "new-$$" "$1"
}
change_agent() {
    sed "$2" "$1" | replace "$1"
}
archive_agent() {
    change_agent "$1" 's/"Archived":false/"Archived":true/; s/"archivedAt":null/"archivedAt":"2040-01-01T11:00:00Z"/'
}
label_agent() {
    mkdir -p "labels/$1"
    printf '%s' "${2#*=}" > "labels/$1/${2%%=*}"
}
got() {
    echo "\"Name\":\"$title\",\"Thinking\":\"${thinking:-auto}\",\"Provider\":\"$provider\",\"Model\":\"${model:-large}\",\"Mode\":\"${mode:-auto}\",\"AvailableModes\":[{\"id\":\"auto\"},{\"id\":\"plan\"}]"
}
[ -f hanging ] && exec sleep 600
[ -f garbled ] && echo "what?" && exit 0
[ -f unreachable ] && refuse DAEMON_UNREACHABLE "Cannot reach the daemon"
[ -f "hold-$command" ] && mv "hold-$command" "held-$command" && {
    while [ -f "held-$command" ]; do sleep 0.02; done
}
while [ -f "paused-$command" ]; do sleep 0.02; done
[ -f "refusing-$command" ] && {
    [ "$command" = run ] && echo "Using workspace" >&2
    refuse REFUSED "The fake refuses: $command"
}
[ "$1 $3" = "inspect --json" ] && {
    [ -f "agents/$2" ] || refuse AGENT_NOT_FOUND "Agent not found: $2"
    cat "agents/$2"
    exit 0
}
[ "$1 $3 $4 $5" = "logs --filter tools --json" ] && {
    [ -f "agents/$2" ] || {
        echo "Error: No agent found matching: $2" >&2
        echo "Use \`paseo ls\` to list available agents" >&2
        exit 1
    }
    [ -f "chats/$2" ] || answer "{\"agentId\":\"$2\",\"items\":[]}"
    cat "chats/$2"
    exit 0
}
[ "$*" = "ls -a -g --json" ] && {
    separator='['
    for agent in agents/*; do
        [ -f "$agent" ] && printf '%s' "$separator" && cat "$agent"
        separator=,
    done
    echo ']'
    exit 0
}
[ "$1 $3 $4 $5" = "logs --filter text --json" ] && {
    [ -f "agents/$2" ] || {
        echo "Error: No agent found matching: $2" >&2
        exit 1
    }
    [ -f "messages/$2" ] || answer "{\"agentId\":\"$2\",\"items\":[]}"
    cat "messages/$2"
    exit 0
}
printf '%s\0' "$@" > "arguments-$command"
id=$(printf '%08x' $$)
case $command in
plugin-ls)
    answer "$(cat plugins)"
    ;;
provider-ls)
    answer '[{"provider":"claude","defaultMode":"auto"},{"provider":"codex","defaultMode":"auto-review"}]'
    ;;
provider-models)
    case $3 in
    claude | codex) answer '[{"id":"large"},{"id":"small"}]' ;;
    *) refuse PROVIDER_ERROR "Unknown provider: $3" ;;
    esac
    ;;
workspace-create)
    while [ $# -gt 0 ]; do
        case $1 in
        --path) project=$2 ;;
        --isolation) isolation=$2 ;;
        --new-branch) branch=$2 ;;
        --base) base=$2 ;;
        --title) title=$2 ;;
        esac
        shift
    done
    [ "$isolation" = local ] && {
        entry="{\"workspaceId\":\"wks_$id\",\"name\":\"$title\",\"cwd\":\"$project\"}"
        echo "$entry" | replace "workspaces/wks_$id"
        answer "$entry"
    }
    [ -f misplacing ] && branch="$branch-1"
    worktree="$state/worktrees/$branch"
    git -C "$project" worktree add --quiet -b "$branch" "$worktree" "$base" >&2 ||
        refuse WORKSPACE_CREATE_FAILED "git failed"
    echo "$project" > "worktrees/$id.project"
    entry="{\"workspaceId\":\"wks_$id\",\"name\":\"$title\",\"cwd\":\"$worktree\"}"
    echo "$entry" | replace "workspaces/wks_$id"
    answer "$entry"
    ;;
workspace-ls)
    list=$(cat workspaces/* 2>/dev/null | tr '\n' ',')
    answer "[${list%,}]"
    ;;
workspace-archive)
    [ -f "workspaces/$3" ] || refuse WORKSPACE_ARCHIVE_FAILED "Workspace not found: $3"
    case " $* " in
    *" --force "*) ;;
    *) grep -l "\"$3\"" agents/* 2>/dev/null | xargs grep -q '"Status":"running"' &&
        refuse WORKSPACE_ARCHIVE_BLOCKED "1 agent is still running and will be stopped." ;;
    esac
    worktree=$(sed 's/.*"cwd":"\([^"]*\)".*/\1/' "workspaces/$3")
    kept=
    if [ -f keeping ]; then
        kept=",\"directoryLeftBehind\":{\"path\":\"$worktree\",\"reason\":\"busy\"}"
    elif [ -f "worktrees/${3#wks_}.project" ]; then
        git -C "$(cat "worktrees/${3#wks_}.project")" worktree remove --force "$worktree" >&2
    fi
    rm "workspaces/$3"
    for agent in $(grep -l "\"$3\"" agents/* 2>/dev/null); do
        archive_agent "$agent"
    done
    answer "{\"status\":\"archived\"$kept}"
    ;;
agent-update)
    agent=$3
    [ -f "agents/$agent" ] || refuse AGENT_NOT_FOUND "Agent not found: $agent"
    shift 3
    while [ $# -gt 0 ]; do
        case $1 in
        --name) printf '%s' "$2" > "names/$agent" && shift ;;
        --label)
            rest="$2,"
            while [ -n "$rest" ]; do
                label=$(printf '%s' "${rest%%,*}" | sed 's/^ *//; s/ *$//')
                case $label in *=*) ;; *) refuse INVALID_LABEL "Invalid label format: $label" ;; esac
                label_agent "$agent" "$label"
                rest=${rest#*,}
            done
            shift
            ;;
        esac
        shift
    done
    answer "{\"agentId\":\"$agent\"}"
    ;;
run)
    agent="$id-0000-4000-8000-000000000000"
    while [ $# -gt 0 ]; do
        case $1 in
        --workspace) workspace=$2 ;;
        --provider) provider=$2 ;;
        --model) model=$2 ;;
        --mode) mode=$2 ;;
        --thinking) thinking=$2 ;;
        --title) title=$2 ;;
        --label)
            label_agent "$agent" "$2"
            value=$(printf '%s' "${2#*=}" | sed 's/["\\]/\\&/g')
            names="$names,\"${2%%=*}\":\"$value\""
            ;;
        --) break ;;
        esac
        shift
    done
    [ -f "workspaces/$workspace" ] || refuse WORKSPACE_NOT_FOUND "Workspace not found: $workspace"
    listed="\"id\":\"$agent\",\"status\":\"running\",\"updatedAt\":\"2040-01-01T09:00:00Z\",\"lastUserMessageAt\":\"2040-01-01T09:00:00Z\",\"archivedAt\":null,\"workspaceId\":\"$workspace\",\"labels\":{${names#,}}"
    echo "{$listed,\"Id\":\"$agent\",\"Status\":\"running\",\"Archived\":false,\"Workspace\":\"$workspace\",$(cat vague 2>/dev/null || got)}" | replace "agents/$agent"
    printf '%s' "$PASEO_AGENT_ID" > "parents/$agent"
    echo "Using workspace $workspace" >&2
    answer "{\"agentId\":\"$agent\",\"status\":\"running\"}"
    ;;
stop)
    [ -f "agents/$2" ] || refuse AGENT_NOT_FOUND "Agent not found: $2"
    change_agent "agents/$2" 's/"running"/"idle"/g'
    answer "{\"agentId\":\"$2\"}"
    ;;
archive)
    [ -f "agents/$2" ] || refuse AGENT_NOT_FOUND "Agent not found: $2"
    grep -q '"Archived":true' "agents/$2" && refuse AGENT_ALREADY_ARCHIVED "Agent $2 is already archived"
    case " $* " in
    *" --force "*) ;;
    *) grep -q '"Status":"running"' "agents/$2" && refuse AGENT_RUNNING "Agent $2 is currently running" ;;
    esac
    archive_agent "agents/$2"
    answer "{\"agentId\":\"$2\",\"status\":\"archived\"}"
    ;;
*) refuse UNKNOWN_COMMAND "The fake does not know: $command" ;;
esac
