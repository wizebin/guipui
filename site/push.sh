#!/bin/sh
# Puts what build.sh made on the website.
# SITE_BUCKET=... SITE_DISTRIBUTION=... site/push.sh
set -eu

cd "$(dirname "$0")/../examples/target/site"
bucket=s3://${SITE_BUCKET:?}
[ -f home/index.html ] && [ -f docs/guipui/index.html ]

# Too large for the distribution to compress, and each address has a number that changes with what's in it.
packed=$(mktemp -d)
trap 'rm -rf "$packed"' EXIT
find home examples -name '*.wasm' | while read -r file; do
    mkdir -p "$packed/$(dirname "$file")"
    brotli -q 11 -w 24 -o "$packed/$file" "$file"
done
aws s3 cp "$packed" "$bucket" --recursive --only-show-errors --content-type application/wasm --content-encoding br \
    --cache-control 'public, max-age=31536000, immutable'
# Pages go last, so none asks for what isn't there yet.
aws s3 sync . "$bucket" --only-show-errors --exclude '*.wasm' --exclude '*.html' --exclude '*.md' --exclude '*.txt' \
    --cache-control 'public, max-age=300'
aws s3 cp . "$bucket" --recursive --only-show-errors --exclude '*' --include '*.md' --include '*.txt' \
    --content-type 'text/plain; charset=utf-8' --cache-control 'public, max-age=300'
aws s3 cp . "$bucket" --recursive --only-show-errors --exclude '*' --include '*.html' \
    --content-type 'text/html; charset=utf-8' --cache-control 'public, max-age=60'
aws s3 sync . "$bucket" --only-show-errors --delete --size-only --exclude '*.wasm' --exclude '*.html'
aws cloudfront create-invalidation --distribution-id "${SITE_DISTRIBUTION:?}" --paths '/*' --query Invalidation.Status --output text
