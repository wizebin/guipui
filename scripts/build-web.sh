#!/bin/sh
# Builds a sample app as a web page.
# scripts/build-web.sh [app]    Without a name it builds the kitchen sink, into examples/target/web/<app>.
set -eu

cd "$(dirname "$0")/.."
. scripts/remap.sh
cd examples
app=${1:-kitchen-sink}
name=$(echo "$app" | tr - _)
page=target/web/$app

# It has to be exactly the version the app was built with.
version=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/"/, "", $3); print $3 }' Cargo.lock)
tool=target/tools/wasm-bindgen-$version
[ -x "$tool/bin/wasm-bindgen" ] || CARGO_ENCODED_RUSTFLAGS= cargo install --quiet --locked --root "$tool" --version "$version" wasm-bindgen-cli

rustup target add wasm32-unknown-unknown
cargo build --locked --profile web --target wasm32-unknown-unknown --package "$app"
rm -rf "$page"
"$tool/bin/wasm-bindgen" --target web --no-typescript --remove-name-section --out-dir "$page" --out-name "$name" \
    "target/wasm32-unknown-unknown/web/$app.wasm"

# Named by what's in them, so a browser never runs an old one it kept.
made=$(cat "$page"/*.js "$page"/*.wasm | cksum | cut -d ' ' -f 1)
cp ../site/logo.svg "$page/logo.svg"
# An app says more about its page in web/head.html, and what it says in words, for whoever can't run it, in web/body.html.
head="<title>$app</title>"
[ ! -f "$app/web/head.html" ] || head=$(cat "$app/web/head.html")
body="<h1>$app</h1><p>An example of <a href=\"https://guipui.com\">guipui</a>, a user interface library for Rust. The page is drawn by it, which needs JavaScript and WebAssembly. Its documentation as text is at <a href=\"https://guipui.com/llms.txt\">guipui.com/llms.txt</a>.</p>"
[ ! -f "$app/web/body.html" ] || body=$(cat "$app/web/body.html")
cat > "$page/index.html" <<HTML
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="color-scheme" content="dark light">
$head
<link rel="icon" href="./logo.svg" type="image/svg+xml">
<style>
body { margin: 0; background: light-dark(#f4f5f7, #0f1420); color: light-dark(#1c2333, #e6eaf2); font: 16px system-ui, sans-serif }
#words { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%) }
#loading { position: fixed; inset: 0; margin: auto; width: 64px; height: 64px; animation: wait 1s ease-in-out infinite alternate }
@keyframes wait { to { transform: translateY(-10px) } }
@media (prefers-reduced-motion: reduce) { #loading { animation: none } }
</style>
<script type="module">
import start from "./$name.js?$made";
const loading = document.getElementById("loading");
start({ module_or_path: "./${name}_bg.wasm?$made" }).then(() => { loading.remove(); document.getElementById("words").remove(); }, (problem) => {
    loading.replaceWith("This couldn't start. A newer browser may help.");
    throw problem;
});
</script>
</head>
<body><img id="loading" src="./logo.svg" alt="Loading"><main id="words">$body</main>
<noscript><style>#words { position: static; width: auto; height: auto; clip-path: none; max-width: 40em; margin: 2em auto; padding: 0 1em } #loading { display: none }</style></noscript></body>
</html>
HTML
../scripts/check-private.sh "$page"/*.wasm "$page"/*.js
du -h "$page"/*.wasm
echo "Serve it, as with: python3 -m http.server --directory examples/$page"
