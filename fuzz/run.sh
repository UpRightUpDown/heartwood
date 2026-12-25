#!/bin/sh
# Runs one target for a while and goes on after every finding.
#
#   fuzz/run.sh TARGET SECONDS [PROCESSES]
#
# The smallest input for each cause goes to fuzz/findings/TARGET, with a text beside it.
# Inputs that ended the program, because they took too long or too much memory, go to
# fuzz/artifacts/TARGET. Build the targets first, as fuzz/README.md says. TARGET_DIR
# names the folder of the build.
#
# Fails when there is a cause that known.txt does not have.
set -u
cd "$(dirname "$0")" || exit 1
target=$1
end=$(($(date +%s) + $2))
program=${TARGET_DIR:-target}/x86_64-unknown-linux-gnu/release/$target
mkdir -p "corpus/$target" "artifacts/$target" "findings/$target"
HEARTWOOD_FINDINGS=$PWD/findings/$target
# A panic is caught, so its memory is not lost, and leaks are looked for in the C interface.
ASAN_OPTIONS=detect_leaks=${LEAKS:-0}:allocator_may_return_null=1
export HEARTWOOD_FINDINGS ASAN_OPTIONS
# How long an input may get. STEP files need the most.
case $target in
step) length=24000 ;;
native) length=8192 ;;
capi) length=400 ;;
*) length=160 ;;
esac
seeds=
[ -d "seeds/$target" ] && seeds=seeds/$target
words=
[ -f "$target.dict" ] && words=-dict=$target.dict
one() {
    log=findings/$target/log-$1.txt
    while left=$((end - $(date +%s))) && [ "$left" -gt 0 ]; do
        "$program" "corpus/$target" $seeds $words -artifact_prefix="artifacts/$target/" \
            -max_total_time="$left" -timeout="${TIMEOUT:-20}" -rss_limit_mb="${MEMORY:-2048}" \
            -max_len="${LENGTH:-$length}" -len_control=0 -reload=30 -print_final_stats=1 >>"$log" 2>&1 &
        id=$!
        # The alarm of libFuzzer takes memory, and waits for ever when the slow input was
        # just doing that, too.
        while sleep 2 && kill -0 $id 2>/dev/null; do
            # Reading the first inputs does not count for the limit on the time.
            [ "$(date +%s)" -gt $((end + 60)) ] && kill -9 $id 2>/dev/null
            if tail -c 600 "$log" | grep -q ALARM; then
                sleep 10
                kill -9 $id 2>/dev/null
            fi
        done
    done
}
i=0
while [ $i -lt "${3:-1}" ]; do
    one $i &
    i=$((i + 1))
done
wait
new=0
for about in "findings/$target"/*/about.txt; do
    [ -f "$about" ] || continue
    cause=$(basename "$(dirname "$about")")
    if ! grep -v '^#' known.txt | while read -r start; do
        case $cause in "$start"*) exit 9 ;; esac
    done; then continue; fi
    echo "NEW $cause"
    cat "$about"
    new=1
done
exit $new
