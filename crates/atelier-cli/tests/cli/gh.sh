#!/bin/sh
cd "$(dirname "$0")/.." || exit 70
echo "$*" >> calls
echo "hint: the fake gh talks on stderr also when it succeeds" >&2
refuse() {
    echo "$1" >&2
    exit 1
}
[ -f unreachable ] && refuse "error connecting to api.github.com"
pull=pulls/$(echo "$3" | tr '/:' '__')
case "$1 $2" in
"pr view")
    [ -f "$pull" ] || refuse "GraphQL: Could not resolve to a PullRequest"
    if [ -s undecided ]; then
        sed -i.old 1d undecided
        sed -e 's/"mergeStateStatus":"[A-Z_]*"/"mergeStateStatus":"UNKNOWN"/' \
            -e 's/"mergeable":"[A-Z]*"/"mergeable":"UNKNOWN"/' "$pull"
    else
        cat "$pull"
    fi
    ;;
"pr merge")
    [ -f refusing-merges ] && refuse "$(cat refusing-merges)"
    head=
    while [ $# -gt 0 ]; do
        [ "$1" = --match-head-commit ] && head=$2
        shift
    done
    grep -q "\"headRefOid\":\"$head\"" "$pull" || refuse "Head branch was modified"
    grep -q '"state":"MERGED"' "$pull" && exit 0
    [ -f queueing ] && exit 0
    sed -e 's/"state":"OPEN"/"state":"MERGED"/' \
        -e 's/"mergedAt":null/"mergedAt":"2041-01-01T10:00:00Z"/' "$pull" > "$pull.new"
    mv "$pull.new" "$pull"
    [ -f failing-after-merges ] && refuse "connection reset"
    exit 0
    ;;
"repo view")
    [ -f before-methods ] && sh ./before-methods >&2
    cat methods
    ;;
*) refuse "the fake gh does not know: $1 $2" ;;
esac
