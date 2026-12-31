#!/bin/sh
# Check that image/Containerfile copies all that Lux's own programs are built
# from, without building the image: follow its stages
# in an empty folder with their own COPY lines, and only look at what is
# there or run cargo check where they build. Then lay out the files with
# lux-image-install, with empty files in place of the programs. CI runs this; it
# needs what builds the shell.
set -eu
cd "$(dirname "$0")/.."
repo=$PWD
# The libraries are checked already, by the lint before this in CI.
export CARGO_TARGET_DIR="$repo/shell/target"
# Always the same folder, so cargo doesn't keep results for each run.
rm -rf shell/target/check-copies
mkdir -p shell/target/check-copies
work=$repo/shell/target/check-copies

# What .containerignore lets through.
mkdir "$work/context" "$work/done"
grep '^[^#!*]' .containerignore > "$work/ignored"
# Unquoted: these are patterns.
# shellcheck disable=SC2046
tar -c --exclude-from="$work/ignored" $(sed -n 's/^!//p' .containerignore) | tar -x -C "$work/context"

# The lines of one stage.
stage() { sed -n "/^FROM .* AS $1\$/,/^FROM /p" image/Containerfile; }

check() {
    echo "check-copies: $1"
    cargo check --quiet --locked --manifest-path "$1"
}

# In order: what is copied only after a build isn't there for it. Each step
# leaves a file in done/, since a changed line here mustn't skip it unnoticed.
for stage in compositor shell vicinae settings din kiwi penguin google-drive; do
    mkdir "$work/$stage"
    cd "$repo"
    stage "$stage" > "$work/$stage.lines"
    cd "$work/$stage"
    while read -r word rest; do
        case "$word $rest" in
        "#"* | "COPY "*" /"*) ;; # Into the system, not the build.
        "COPY "*)
            to=${rest##* }
            for from in ${rest% *}; do
                mkdir -p "$(dirname "$to/x")"
                # A folder's contents, as COPY does.
                if [ -d "$work/context/$from" ]; then
                    cp -r "$work/context/$from/." "$to/"
                else
                    case $to in
                    */) cp "$work/context/$from" "$to" ;;
                    *) rmdir "$to" && cp "$work/context/$from" "$to" ;;
                    esac
                fi
            done
            ;;
        *compositor/build.sh*)
            [ "$(cd "$repo/compositor" && ls -R patches plugins)" = "$(cd compositor && ls -R patches plugins)" ] ||
                { echo "check-copies: not all of compositor/ is copied" >&2; exit 1; }
            touch "$work/done/compositor"
            ;;
        *apps/build-*)
            app=$(expr "$rest" : '.*apps/build-\([a-z-]*\)\.sh')
            set -- "apps/build-$app.sh" "apps/patches/$app" "apps/$app-skel" "apps/$app"
            [ "$app" != google-drive ] || set -- "$@" apps/patches/goa
            for from; do
                [ "$(cd "$repo" && ls -RA "$from" 2>&1)" = "$(ls -RA "$from" 2>&1)" ] ||
                    { echo "check-copies: $from isn't copied" >&2; exit 1; }
            done
            touch "$work/done/$app"
            ;;
        *theme/generate.py*) python3 theme/generate.py ;;
        *theme/build-symbols.sh*)
            [ "$(cd "$repo" && ls -R theme/icons theme/build-symbols.sh)" = "$(ls -R theme/icons theme/build-symbols.sh)" ] ||
                { echo "check-copies: not all of theme/icons is copied" >&2; exit 1; }
            touch "$work/done/symbols"
            ;;
        "cargo build "*shell/Cargo.toml*)
            check shell/Cargo.toml
            touch "$work/done/shell"
            ;;
        *settings/build.sh*)
            check settings/pages/Cargo.toml
            touch "$work/done/settings"
            ;;
        *lux-image-install*)
            mkdir -p shell/target/release apps/build/prefix/bin
            for program in shell dock notifications capture bridge greeter polkit locker weather events welcome tiles; do
                touch "shell/target/release/lux-$program"
            done
            "$work/context/image/stage/lux-image-install" "$work/out"
            touch "$work/done/install"
            ;;
        esac
    done < "$work/$stage.lines"
done
for step in compositor shell settings install satty pods xembsni gtklock icons symbols vicinae din kiwi penguin google-drive; do
    [ -e "$work/done/$step" ] || { echo "check-copies: didn't find where the image does this: $step" >&2; exit 1; }
done
echo "check-copies: all there"
