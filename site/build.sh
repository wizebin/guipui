#!/bin/sh
# Builds the whole website into examples/target/site.
set -eu

cd "$(dirname "$0")/.."
site=examples/target/site
front=$site/home
source=https://github.com/wizebin/guipui
examples="animator byte-explorer disk-space kitchen-sink screenshot svg-editor"

for app in home $examples; do
    scripts/build-web.sh "$app"
done
rm -rf "$site"
mkdir -p "$site/examples"
cp -R examples/target/web/home "$front"
for app in $examples; do
    cp -R "examples/target/web/$app" "$site/examples/$app"
done

cp -R site/pages/. "$front/"
cp README.md docs/*.md "$front/llms/"
# Links from one to another work once they're all in one folder.
sed -i.old -e 's|](docs/|](|g' -e 's|](\.\./README.md|](README.md|g' \
    -e "s|](\(\.\./\)*\(examples/[^)]*\.png\))|]($source/raw/main/\2)|g" \
    -e "s|](\(\.\./\)*\(examples/[^)]*\))|]($source/tree/main/\2)|g" \
    -e "s|](\([A-Z]*\))|]($source/blob/main/\1)|g" -e "s|](CONTRIBUTING.md)|]($source/blob/main/CONTRIBUTING.md)|g" "$front"/llms/*.md
rm "$front"/llms/*.old
for page in README guide reference changes mobile mac native accessibility mcp; do
    cat "$front/llms/$page.md"
    printf '\n\n'
done > "$front/llms-full.txt"

. scripts/remap.sh
made=target/site-docs
rm -rf "$made/doc"
RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --all-features --no-deps --target-dir "$made"
cp -R "$made/doc" "$site/docs"
rm -f "$site/docs/.lock"
cat > "$site/docs/index.html" <<'HTML'
<!doctype html>
<meta charset="utf-8">
<title>guipui docs</title>
<meta http-equiv="refresh" content="0; url=guipui/index.html">
<a href="guipui/index.html">guipui docs</a>
HTML

find "$site" -type f -print0 | xargs -0 scripts/check-private.sh
du -sh "$site"
