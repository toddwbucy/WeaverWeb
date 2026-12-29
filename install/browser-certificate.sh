#!/usr/bin/env bash
# A certificate that a person's browser trusts, for the browser's listener of
# Weaver Web (Spec 2.13), from a small authority of the installation's own.
#
# A browser refuses passkeys on a page whose certificate warning was clicked
# past, so the certificate has to be trusted. Each device trusts this
# authority once, by its fingerprint, and a renewal is then seen by no device.
#
#   browser-certificate.sh make --authority DIR --name NAME
#   browser-certificate.sh sign --authority DIR --certificate FILE --key FILE [--group GROUP]
#   browser-certificate.sh back --authority DIR --certificate FILE --key FILE
#   browser-certificate.sh show --authority DIR
#
# make   makes the authority: ten years, for NAME alone. It never replaces one.
# sign   signs a certificate of 397 days for that name, with a new key, checks
#        both, keeps the pair in use before, and puts the new pair in its place.
#        Run it again to renew. GROUP is the group that reads the key: needed
#        the first time alone, as a renewal keeps the owner, group and mode.
# back   puts the pair before the last sign in its place again.
# show   prints the authority's certificate, which a device imports, and its
#        fingerprint. It prints no key.
#
# FILE and FILE are the config's `tls_certificate` and `tls_key`, NAME the host
# of its `origin`. The server reads the pair at its start, so restart it after
# sign and after back.
#
# DIR belongs to whoever runs this, root on a server, at 0700, and to nobody
# else: who holds the authority's key can pass for Weaver Web. It is not the
# connectors' authority (`authority_dir`), and DIR is never that folder.
set -euo pipefail
umask 077
export LC_ALL=C

AUTHORITY_DAYS=3650
# Under the 398 days that some browsers take at most.
CERTIFICATE_DAYS=397

say() { printf '%s\n' "$*"; }
stop() { printf 'Stopped: %s\n' "$*" >&2; exit 1; }
usage() { sed -n '9,12s/^# *//p' "$0" >&2; exit 2; }

VERB=${1:-}; [ $# -gt 0 ] && shift
DIR='' NAME='' CERTIFICATE='' KEY='' GROUP=''
while [ $# -gt 0 ]; do
  [ $# -ge 2 ] || usage
  case $1 in
    --authority) DIR=$2 ;;
    --name) NAME=$2 ;;
    --certificate) CERTIFICATE=$2 ;;
    --key) KEY=$2 ;;
    --group) GROUP=$2 ;;
    *) usage ;;
  esac
  shift 2
done
case $VERB in
  make) [ -n "$DIR" ] && [ -n "$NAME" ] && [ -z "$CERTIFICATE$KEY$GROUP" ] || usage ;;
  sign) [ -n "$DIR" ] && [ -n "$CERTIFICATE" ] && [ -n "$KEY" ] && [ -z "$NAME" ] || usage ;;
  back) [ -n "$DIR" ] && [ -n "$CERTIFICATE" ] && [ -n "$KEY" ] && [ -z "$NAME$GROUP" ] || usage ;;
  show) [ -n "$DIR" ] && [ -z "$NAME$CERTIFICATE$KEY$GROUP" ] || usage ;;
  *) usage ;;
esac
for p in "$DIR" "$CERTIFICATE" "$KEY"; do
  case $p in ''|/*) ;; *) stop "$p is not a whole path. Begin it with /." ;; esac
done
command -v openssl >/dev/null || stop "openssl is not installed."

ROOT=$DIR/authority.pem
ROOT_KEY=$DIR/authority.key
KEPT=$DIR/before

own_folder() {
  [ ! -L "$DIR" ] && [ -d "$DIR" ] || stop "$DIR is not a folder."
  [ -O "$DIR" ] || stop "$DIR belongs to another account."
  [ "$(stat -c %a "$DIR")" = 700 ] || stop "$DIR is open to others. Its mode must be 0700."
}
one_at_a_time() {
  exec 9>"$DIR/lock"
  flock -n 9 || stop "another run of this holds $DIR."
}
stands() {
  own_folder
  [ -s "$ROOT" ] && [ -s "$ROOT_KEY" ] || stop "no authority stands in $DIR. Run make first."
}
# The one host that the authority may name, read from its own limit.
name_of() { openssl x509 -in "$1" -noout -ext nameConstraints | sed -n 's/^ *DNS:\([^,]*\)$/\1/p'; }
fingerprint() { openssl x509 -in "$1" -noout -fingerprint -sha256 | sed 's/^[^=]*=//'; }
ends() { openssl x509 -in "$1" -noout -enddate | sed 's/^notAfter=//'; }
key_fits() {
  local of_certificate of_key
  of_certificate=$(openssl x509 -in "$1" -noout -pubkey) && of_key=$(openssl pkey -in "$2" -pubout) || return 1
  [ -n "$of_key" ] && [ "$of_certificate" = "$of_key" ]
}

make_authority() {
  # Lowercase, as a browser writes an origin's host; no address, no wildcard.
  local label='[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?'
  [[ ${#NAME} -le 253 && $NAME =~ ^$label(\.$label)*$ && ! $NAME =~ (^|\.)[0-9]+$ ]] ||
    stop "$NAME is not a host name in lowercase. Take the host of the config's origin."
  if [ -e "$DIR" ] || [ -L "$DIR" ]; then
    own_folder
    [ -z "$(ls -A "$DIR")" ] || stop "$DIR is not empty. An authority is never replaced: name a new folder."
  else
    mkdir -m 0700 "$DIR"
  fi
  one_at_a_time
  local new; new=$(mktemp -d "$DIR/new.XXXXXX")
  trap 'rm -rf -- "$DIR"/new.*' EXIT
  # The limit to NAME, and what is under it, holds for host names alone, so
  # every address is shut out beside it.
  cat > "$new/cnf" <<CNF
[req]
distinguished_name = dn
prompt = no
x509_extensions = ext
[dn]
CN = Weaver Web authority
[ext]
basicConstraints = critical, CA:TRUE, pathlen:0
keyUsage = critical, keyCertSign, cRLSign
subjectKeyIdentifier = hash
nameConstraints = critical, permitted;DNS:$NAME, excluded;IP:0.0.0.0/0.0.0.0, excluded;IP:0:0:0:0:0:0:0:0/0:0:0:0:0:0:0:0
CNF
  openssl req -x509 -new -sha256 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
    -days "$AUTHORITY_DAYS" -set_serial "0x$(openssl rand -hex 16)" \
    -config "$new/cnf" -keyout "$new/key" -out "$new/pem" 2>"$new/said" || { cat "$new/said" >&2; stop "openssl made no authority."; }
  key_fits "$new/pem" "$new/key" || stop "the authority's key does not fit it."
  sync "$new/key" "$new/pem"
  mv "$new/key" "$ROOT_KEY"
  mv "$new/pem" "$ROOT"
  sync "$DIR"
  say "The authority stands in $DIR, for $NAME alone, until $(ends "$ROOT")."
  say "Its fingerprint (SHA-256): $(fingerprint "$ROOT")"
  say "Next: sign. Then show, for the devices."
}

# Both files stand beside their places first, so that each move is one step.
place() { # <certificate> <key>
  mv -f "$2" "$KEY"
  mv -f "$1" "$CERTIFICATE"
  sync "$(dirname "$KEY")" "$(dirname "$CERTIFICATE")"
}
# A file's owner, group and mode as its place has them.
dressed() { # <new> <place>
  chown --reference="$2" "$1" && chmod --reference="$2" "$1" || stop "$1 cannot take the owner and mode of $2."
}
both_or_none() {
  [ "$CERTIFICATE" != "$KEY" ] || stop "the certificate and the key are one file."
  local p; for p in "$CERTIFICATE" "$KEY"; do
    [ ! -L "$p" ] || stop "$p is a link. Name the file itself."
    [ -d "$(dirname "$p")" ] || stop "$(dirname "$p") is not a folder."
  done
  if [ -e "$CERTIFICATE" ] || [ -e "$KEY" ]; then
    [ -f "$CERTIFICATE" ] && [ -f "$KEY" ] || stop "one of $CERTIFICATE and $KEY stands without the other. Move it away, then run this again."
    return 0
  fi
  return 1
}

sign() {
  stands
  one_at_a_time
  local name first='' left days
  name=$(name_of "$ROOT"); [ -n "$name" ] || stop "$ROOT names no host."
  both_or_none || first=yes
  [ -z "$first" ] || [ -n "$GROUP" ] || stop "no pair stands yet, so --group must name the group that reads the key."
  [ -n "$first" ] || [ -z "$GROUP" ] || stop "a pair stands, and its group is kept. Leave --group out."
  # Never past the authority's own end, where every browser would refuse it.
  left=$(( ($(date -d "$(ends "$ROOT")" +%s) - $(date +%s)) / 86400 ))
  days=$CERTIFICATE_DAYS; [ "$left" -ge "$days" ] || days=$left
  [ "$days" -ge 1 ] || stop "the authority has ended. Make a new one in a new folder."
  local new cert_new key_new; new=$(mktemp -d "$DIR/new.XXXXXX")
  cert_new=$(mktemp "$CERTIFICATE.new.XXXXXX") && key_new=$(mktemp "$KEY.new.XXXXXX") || stop "nothing can be written beside the pair."
  # The names are kept for the trap, which runs once this function is gone.
  LEFT=("$cert_new" "$key_new"); trap 'rm -rf -- "$DIR"/new.*; rm -f -- "${LEFT[@]}"' EXIT
  cat > "$new/cnf" <<CNF
[req]
distinguished_name = dn
prompt = no
[dn]
CN = Weaver Web
[ext]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = serverAuth
subjectKeyIdentifier = hash
authorityKeyIdentifier = keyid
subjectAltName = DNS:$name
CNF
  { openssl req -new -sha256 -newkey ec -pkeyopt ec_paramgen_curve:prime256v1 -nodes \
      -config "$new/cnf" -keyout "$new/key" -out "$new/csr" &&
    openssl x509 -req -sha256 -in "$new/csr" -CA "$ROOT" -CAkey "$ROOT_KEY" \
      -set_serial "0x$(openssl rand -hex 16)" -days "$days" \
      -extfile "$new/cnf" -extensions ext -out "$new/pem"; } 2>"$new/said" ||
    { cat "$new/said" >&2; stop "openssl signed nothing. The pair in use is as it was."; }
  # What a browser checks, before anything in use is touched.
  openssl verify -x509_strict -CAfile "$ROOT" -purpose sslserver -verify_hostname "$name" "$new/pem" >"$new/said" 2>&1 &&
    key_fits "$new/pem" "$new/key" ||
    { cat "$new/said" >&2; stop "the new certificate does not pass. The pair in use is as it was."; }
  cat "$new/pem" > "$cert_new"; cat "$new/key" > "$key_new"
  if [ -n "$first" ]; then
    chmod 0644 "$cert_new"
    chgrp "$GROUP" "$key_new" && chmod 0640 "$key_new" || stop "the key cannot be given to the group $GROUP."
  else
    dressed "$cert_new" "$CERTIFICATE"; dressed "$key_new" "$KEY"
    # The pair before, whole or not at all. One that a stop between the two
    # moves left unmatched is no pair, and what is kept already stays.
    if key_fits "$CERTIFICATE" "$KEY"; then
      mkdir "$new/before"
      cp -p "$CERTIFICATE" "$new/before/certificate"; cp -p "$KEY" "$new/before/key"
      sync "$new/before/certificate" "$new/before/key"
      rm -rf -- "$KEPT"; mv "$new/before" "$KEPT"
    fi
  fi
  sync "$cert_new" "$key_new" "$DIR"
  place "$cert_new" "$key_new"
  say "The certificate for $name is in place, until $(ends "$CERTIFICATE")."
  [ "$days" = "$CERTIFICATE_DAYS" ] || say "It ends with the authority. Make a new authority before then."
  say "Restart Weaver Web now. Run this again before that day to renew it."
}

back() {
  stands
  one_at_a_time
  [ -f "$KEPT/certificate" ] && [ -f "$KEPT/key" ] || stop "no pair from before is kept in $DIR."
  key_fits "$KEPT/certificate" "$KEPT/key" || stop "the pair kept in $KEPT does not fit together."
  both_or_none || stop "no pair stands at those two places."
  local cert_new key_new
  cert_new=$(mktemp "$CERTIFICATE.new.XXXXXX") && key_new=$(mktemp "$KEY.new.XXXXXX") || stop "nothing can be written beside the pair."
  LEFT=("$cert_new" "$key_new"); trap 'rm -f -- "${LEFT[@]}"' EXIT
  cat "$KEPT/certificate" > "$cert_new"; cat "$KEPT/key" > "$key_new"
  dressed "$cert_new" "$CERTIFICATE"; dressed "$key_new" "$KEY"
  sync "$cert_new" "$key_new"
  place "$cert_new" "$key_new"
  say "The pair from before is in place, until $(ends "$CERTIFICATE"). Restart Weaver Web now."
}

show() {
  stands
  say "The authority for $(name_of "$ROOT"), until $(ends "$ROOT")."
  say "Its fingerprint (SHA-256): $(fingerprint "$ROOT")"
  openssl x509 -in "$ROOT"
}

case $VERB in
  make) make_authority ;;
  sign) sign ;;
  back) back ;;
  show) show ;;
esac
