#!/usr/bin/env bash
# Make Botgma's code signing identity, once: a self-signed certificate "Botgma Code Signing" in
# the login keychain, which scripts/bundle-macos.sh signs the app with. macOS ties the
# permissions a user grants (Documents folder, Accessibility) to the app's signature: with the
# same certificate in every version, they survive updates, where an ad hoc signature changes
# with each build and asks again.
#
#   scripts/codesign-identity.sh <folder>
#
# Writes in <folder> (created, readable only by you) what the release workflow needs, for its
# secrets (docs/install.md#code-signing-identity): codesign.p12.b64 (certificate and private
# key) and codesign.password. Delete the folder once they are set. Losing the identity costs one
# more permission prompt per user, with the next certificate.
set -euo pipefail

name="Botgma Code Signing"
out="${1:?usage: scripts/codesign-identity.sh <folder>}"
if security find-identity -p codesigning | grep -qF "\"$name\""; then
  echo "\"$name\" is already in your keychain: export it from Keychain Access instead of making a new one" >&2
  exit 1
fi
[ -e "$out" ] && { echo "$out already exists" >&2; exit 1; }
mkdir -m 700 -p "$out"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cat > "$work/cert.cnf" <<CNF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $name
[ext]
basicConstraints = critical,CA:false
keyUsage = critical,digitalSignature
extendedKeyUsage = critical,codeSigning
CNF
echo "→ certificate \"$name\" (valid 20 years)"
openssl req -x509 -newkey rsa:3072 -nodes -days 7300 -config "$work/cert.cnf" \
  -keyout "$work/key.pem" -out "$work/cert.pem" 2>/dev/null
password="$(openssl rand -hex 24)"
# The algorithms macOS's `security import` reads (OpenSSL 3+ defaults to ones it rejects).
openssl pkcs12 -export -inkey "$work/key.pem" -in "$work/cert.pem" -name "$name" \
  -keypbe PBE-SHA1-3DES -certpbe PBE-SHA1-3DES -macalg sha1 \
  -passout "pass:$password" -out "$work/codesign.p12"

echo "→ login keychain"
security import "$work/codesign.p12" -P "$password" -T /usr/bin/codesign >/dev/null

base64 < "$work/codesign.p12" > "$out/codesign.p12.b64"
printf '%s' "$password" > "$out/codesign.password"
chmod 600 "$out/codesign.p12.b64" "$out/codesign.password"
echo "done — the workflow's secrets are in $out"
