#!/bin/sh
# Certificates for tests/attest, made fresh with OpenSSL each run into the folder given (none of
# them is kept in the repository): a root and an intermediate of this test's own, leaves for
# each attestation format, and chains made to be refused.
#
#   sh tests/attest/make.sh <folder>
#
# Needs OpenSSL 3.4 or later (-not_before, -not_after). The folder then holds, in PEM:
#   root.pem (EC P-256, a CA)            inter.pem (RSA 2048, a CA of path length 0, by root, ECDSA)
#   other.pem (a root of the same name as root.pem, another key)   stranger.pem (another root)
#   leaf.pem (EC P-256, by inter, RSA-PSS; the AAGUID and transports extensions)
#   leaf1.pem (the same key, by inter, PKCS #1 v1.5)   expired.pem (ended in 2021)
#   sub.pem (issued by leaf.pem, which is no CA)   deep.pem (by a CA under inter: too deep)
#   ed-root.pem, ed-leaf.pem (Ed25519)   p384-root.pem, p384-leaf.pem (P-384, ECDSA SHA-384)
#   u2f.pem (P-256, by root itself: x5c of fido-u2f is one certificate; no extensions but basic constraints)
#   tpm-aik.pem (RSA, empty subject, the TCG names as a critical subjectAltName, the EKU 2.23.133.8.3)
#   apple*.pem, android*.pem (below), with each leaf's key as <name>.key (PKCS #8);
#   roots/ is a folder with root.pem alone.
set -eu
dir=$1
mkdir -p "$dir"
cd "$dir"
ssl=${OPENSSL:-openssl}
v=$($ssl version | sed -E 's/^OpenSSL ([0-9]+)\.([0-9]+).*/\1 \2/')
set -- $v
if [ "${1:-0}" -lt 3 ] || { [ "$1" -eq 3 ] && [ "$2" -lt 4 ]; }; then
  echo "make.sh: OpenSSL 3.4 or later is needed (this is $($ssl version))" >&2
  exit 1
fi

cat > ext.cnf <<'CNF'
[ca]
basicConstraints = critical, CA:TRUE
keyUsage = critical, keyCertSign, cRLSign
subjectKeyIdentifier = hash
[ca0]
basicConstraints = critical, CA:TRUE, pathlen:0
keyUsage = critical, keyCertSign, cRLSign
[leaf]
basicConstraints = critical, CA:FALSE
keyUsage = digitalSignature
1.3.6.1.4.1.45724.1.1.4 = ASN1:FORMAT:HEX,OCTETSTRING:f1d0f1d0f1d0f1d0f1d0f1d0f1d0f1d0
1.3.6.1.4.1.45724.2.1.1 = ASN1:FORMAT:HEX,BITSTRING:30
[plain]
basicConstraints = CA:FALSE
[odd]
basicConstraints = critical, CA:FALSE
1.2.3.4.5 = critical, ASN1:NULL
[tpm]
basicConstraints = critical, CA:FALSE
keyUsage = critical, digitalSignature
extendedKeyUsage = 2.23.133.8.3
subjectAltName = critical, dirName:tpm_dir
[tpm_dir]
x.2.23.133.2.1 = id:FFFFF1D0
x.2.23.133.2.2 = NPCT6xx
x.2.23.133.2.3 = id:13
CNF

cat > apple.cnf <<'CNF'
[apple]
basicConstraints = critical, CA:FALSE
1.2.840.113635.100.8.2 = ASN1:SEQUENCE:apple_seq
[apple_seq]
nonce = EXP:1,FORMAT:HEX,OCTETSTRING:$ENV::NONCE
CNF

# Android's key description: version 3, TEE, the challenge, and its two authorization lists
# (purpose sign, origin generated, in the TEE's). TEE=tee_all puts allApplications there too.
cat > android.cnf <<'CNF'
[android]
1.3.6.1.4.1.11129.2.1.17 = ASN1:SEQUENCE:key_description
[key_description]
attestationVersion = INTEGER:3
attestationSecurityLevel = ENUMERATED:1
keymasterVersion = INTEGER:4
keymasterSecurityLevel = ENUMERATED:1
attestationChallenge = FORMAT:HEX,OCTETSTRING:$ENV::NONCE
uniqueId = OCTETSTRING:
softwareEnforced = SEQUENCE:software
teeEnforced = SEQUENCE:$ENV::TEE
[software]
[tee]
purpose = EXP:1,SETWRAP,INTEGER:2
origin = EXP:702,INTEGER:0
[tee_all]
purpose = EXP:1,SETWRAP,INTEGER:2
allApplications = EXP:600,NULL
origin = EXP:702,INTEGER:0
CNF

key() { $ssl genpkey -algorithm EC -pkeyopt ec_paramgen_curve:"$2" -out "$1.key" 2>/dev/null; }
rsa() { $ssl genpkey -algorithm RSA -pkeyopt rsa_keygen_bits:2048 -out "$1.key" 2>/dev/null; }
# `root name subject`: a self-signed CA.
root() { $ssl req -new -x509 -key "$1.key" -subj "$2" -days 3650 -extensions "${3:-ca}" -config ext.cnf -out "$1.pem" 2>/dev/null; }
# `issue name subject issuer section [more]`: name.key's certificate, by issuer.
issue() {
  n=$1 s=$2 by=$3 sec=$4
  shift 4
  $ssl req -new -key "$n.key" -subj "$s" -out "$n.csr" 2>/dev/null
  $ssl x509 -req -in "$n.csr" -CA "$by.pem" -CAkey "$by.key" -set_serial "0x$(od -An -N8 -tx1 /dev/urandom | tr -d ' \n')" -days 3650 -extfile ext.cnf -extensions "$sec" "$@" -out "$n.pem" 2>/dev/null
  rm -f "$n.csr"
}
# (A self-signed root of the request's own, written with an empty config: req needs one.)
printf '[req]\ndistinguished_name = dn\n[dn]\n' >> ext.cnf

key root P-256
root root "/C=GB/O=Mote Tests/CN=Attestation Root"
key other P-256
root other "/C=GB/O=Mote Tests/CN=Attestation Root"
key stranger P-256
root stranger "/C=GB/O=Somebody Else/CN=Another Root"
rsa inter
issue inter "/C=GB/O=Mote Tests/CN=Attestation CA" root ca0
key leaf P-256
issue leaf "/C=GB/O=Mote Tests/OU=Authenticator Attestation/CN=Test Key" inter leaf -sigopt rsa_padding_mode:pss -sigopt rsa_pss_saltlen:32 -sha256
cp leaf.key leaf1.key
$ssl req -new -key leaf.key -subj "/C=GB/O=Mote Tests/OU=Authenticator Attestation/CN=Test Key" -out l1.csr 2>/dev/null
$ssl x509 -req -in l1.csr -CA inter.pem -CAkey inter.key -set_serial 7 -days 3650 -extfile ext.cnf -extensions leaf -out leaf1.pem 2>/dev/null
$ssl x509 -req -in l1.csr -CA inter.pem -CAkey inter.key -set_serial 8 -not_before 20200101000000Z -not_after 20210101000000Z -extfile ext.cnf -extensions leaf -out expired.pem 2>/dev/null
$ssl x509 -req -in l1.csr -CA inter.pem -CAkey inter.key -set_serial 9 -days 3650 -extfile ext.cnf -extensions odd -out odd.pem 2>/dev/null
rm -f l1.csr
key sub P-256
issue sub "/C=GB/O=Mote Tests/CN=Below a Leaf" leaf plain
# (A CA under inter, whose path length of 0 allows none.)
key ca2 P-256
issue ca2 "/C=GB/O=Mote Tests/CN=Too Deep CA" inter ca
key deep P-256
issue deep "/C=GB/O=Mote Tests/CN=Too Deep" ca2 plain
$ssl genpkey -algorithm ED25519 -out ed-root.key
root ed-root "/C=GB/O=Mote Tests/CN=Ed25519 Root"
$ssl genpkey -algorithm ED25519 -out ed-leaf.key
issue ed-leaf "/C=GB/O=Mote Tests/CN=Ed25519 Leaf" ed-root plain
key p384-root P-384
root p384-root "/C=GB/O=Mote Tests/CN=P-384 Root"
key p384-leaf P-384
issue p384-leaf "/C=GB/O=Mote Tests/CN=P-384 Leaf" p384-root plain -sha384
key u2f P-256
issue u2f "/CN=U2F Test Key" root plain
rsa tpm-aik
$ssl req -new -key tpm-aik.key -subj "/" -out tpm.csr 2>/dev/null
$ssl x509 -req -in tpm.csr -CA inter.pem -CAkey inter.key -set_serial 11 -days 3650 -extfile ext.cnf -extensions tpm -out tpm-aik.pem 2>/dev/null
rm -f tpm.csr
# The passkeys apple and android-key attest, made here whole (a test cannot run OpenSSL, and
# their certificates hold what was signed): each one's key, its authenticator data (RP ID
# localhost, UP UV AT, the AAGUID of zeros, the id 01…10, the key in COSE) as <name>.data, a
# client data hash as <name>.hash, both in hex; and its certificates, by inter: apple.pem (the
# nonce SHA-256(data ‖ hash)), apple-other.pem (another nonce); android.pem (the challenge, the
# hash), android-other.pem (another challenge), android-all.pem (allApplications too).
hex() { xxd -p | tr -d '\n'; }
sha() { $ssl dgst -sha256 -binary | hex; }
apple_android() {
  k=$1
  key "$k" P-256
  pub=$($ssl pkey -in "$k.key" -pubout -outform DER | tail -c 64 | hex)
  x=$(printf %s "$pub" | cut -c1-64)
  y=$(printf %s "$pub" | cut -c65-128)
  printf %s "$(printf localhost | sha)45000000000000000000000000000000000000000000100102030405060708090a0b0c0d0e0f10a5010203262001215820${x}225820${y}" > "$k.data"
  printf "%s client data" "$k" | sha > "$k.hash"
  $ssl req -new -key "$k.key" -subj "/CN=$k passkey" -out "$k.csr" 2>/dev/null
}
# `made name csr section nonce tee`: a certificate of the csr's key by inter, with a nonce.
made() {
  NONCE=$4 TEE=${5:-tee} $ssl x509 -req -in "$2.csr" -CA inter.pem -CAkey inter.key -days 3650 -extfile "$2.cnf" -extensions "$3" -out "$1.pem" 2>/dev/null
}
apple_android apple
made apple apple apple "$(cat apple.data apple.hash | xxd -r -p | sha)"
made apple-other apple apple "$(printf other | sha)"
apple_android android
made android android android "$(cat android.hash)"
made android-other android android "$(printf other | sha)"
made android-all android android "$(cat android.hash)" tee_all
rm -f apple.csr android.csr
mkdir -p roots
cp root.pem roots/root.pem
echo "made $(ls *.pem | wc -l | tr -d ' ') certificates in $dir"
