# Second factors: codes and passkeys

A code from an authenticator app ([totp](../extensions/totp/README.md)),
and passkeys ([passkey](../extensions/passkey/README.md)), checked on the
back end and fitted into the accounts and sessions of
[`auth`](back-end.md#signing-in): an account that has one is not signed in
by its password alone, and a call can ask for a factor shown lately.
Back to the [map](README.md).

```text
use "pkg:totp/totp.mote"
use "pkg:passkey/passkey.mote"

// Money leaves only for someone who showed a second factor in the last ten minutes.
server fn payout(cents: number): string requires secondFactor(10)
  …

action enter
  auth.signIn(email, password) else err => (err.kind == "second" ? askForCode = true : none)
```

## In auth

| | |
|---|---|
| `auth.secondFactor(userId, kind, on)` | Whether the account has a second factor of that kind (`"totp"`, `"passkey"`, a word of the program's). The extensions say so as one is added and the last taken away. Back end only. |
| `auth.hasSecondFactor(userId)` | Whether it has one of any kind. |
| `auth.signIn(email, password)` | For an account with one: the password is checked, and the call **fails with the kind `"second"`** ("a second factor is asked for: …"). The browser has a session that owes it: nobody's (`auth.me()` is none, `requires signedIn` is `401`) until the factor is shown. |
| `auth.owed()` | Who owes theirs in this session, `{id, email}`, or none. A page may ask it, to show the field for the code. |
| `auth.secondPassed()` | The program checked a factor of this call's person (the one owed, or the one signed in): their session has it as of now. Back end only: what calls it is the check. |
| `auth.secondAt()` | When this session last showed one (ms), 0 for never. |
| `auth.signInAs(userId, {second: true})` | For a way in that was two factors itself (a passkey that checked it was the person): nothing is owed. Without it, an account with a factor owes one after `signInAs` too (a sign-in with Google, say). |
| `requires secondFactor(10)` | A session that showed a factor in the last ten minutes (`secondFactor` alone: in this session at all). Refused, the call fails with the kind `"second"`, so that the page asks for it and calls again. Never true for an API key or token. |

Sessions an account had before it got a factor are left as they are (they
have shown none: `secondFactor(…)` refuses them until they do). Acting as
someone shows nothing of theirs.

## Codes from an app: totp

`TOTP_KEY` (a secret) seals the apps' secrets; `TOTP_ISSUER` is what the app
shows the code under (the app's name unset).

| `server fn` | |
|---|---|
| `totpBegin()` | A new secret for whoever is signed in: `{secret, uri, svg}`: the secret to type (base32, in fours), the `otpauth://` address, and its QR code as an SVG. `TotpQr uri=…` shows it. |
| `totpConfirm(code)` | The first code from the app: it is on, the session has shown it, and ten recovery codes are given, once. |
| `totpCheck(code)` | A code, or a recovery code, for whoever owes one or is signed in: `auth.secondPassed()`. |
| `totpNewRecovery()`, `totpOff()` | For someone who showed a factor in the last five minutes. |
| `totpState()` | `{on, recoveryLeft}`. |

RFC 6238 (30-second steps, six digits, SHA-1, as every app has it) over RFC
4226. The step before and after are taken; **a step whose code was taken is
never taken again**, nor any before it; ten wrong codes in a row and the
account takes none for a quarter of an hour (and ten a minute from one
address). Recovery codes are kept as hashes, each good once.

**The QR code** is drawn by `extensions/totp/qr.mote`, a QR writer in
ordinary Mote (byte mode, level M, versions 1 to 10, the mask of least
penalty): `qrGrid(text)`, `qrSvg(text, scale)`, `qrUrl(text)`. It is for
any short text, in a page or on the back end.

## Passkeys

`PASSKEY_RP_ID` (the domain they are made for; unset, the host the request
came to), `PASSKEY_ORIGINS` (the addresses a page may ask from), `PASSKEY_NAME`.

| | |
|---|---|
| `press=passkeyAdd` | Makes a passkey on this device for whoever is signed in. (Someone with a factor shows it first.) |
| `press=passkeySignIn` | Signs in with one: any of this site's on the device, the person chooses. |
| `passkeyRegisterBegin()`, `passkeyRegisterFinish(handle, made, name)` | The two halves of making one, for a page of the program's own. |
| `passkeySignInBegin()`, `passkeySignInFinish(handle, got)` | Of signing in. A passkey that checked it was the person (UV) is both factors: nothing is owed. |
| `passkeyCheck(handle, got)` | A passkey as the second factor of whoever owes one, or is asked again. |
| `passkeyList()`, `passkeyRemove(id)` | Theirs, each `{id, name, made, last, aaguid, backup, transports}`; taking one away asks for a factor in the last five minutes. |
| `passkeysOf(userId)`, `passkeySalt(id)` | For the back end's own code: an account's passkeys (the same rows), and the salt one's PRF output is asked with. |

What the back end checks, every byte (WebAuthn Level 2, 7.1 and 7.2): the
client data's `type`, `challenge` (made here, five minutes, once) and
`origin` (never another site's frame); the authenticator data's hash of the
RP ID, its flags (UP; UV to sign in), its counter (one that goes back is a
copied passkey, refused and said in the log); the public key from its COSE
form (ES256, RS256, EdDSA: [`cbor`](data.md#cbor)); the signature over the
authenticator data and the client data's hash (ECDSA in DER:
[`der: true`](data.md#signatures-with-a-key-pair)); the user handle.
No attestation statement is checked ([below](#attestation-asked-for-kept-not-checked)).

### What a program may say of its passkeys

Four fns the extension [wants](language.md#what-a-package-wants-of-its-taker),
each with a default: a program that declares none has what it had.

```text
fn passkeyMax(user: string): number = 2
fn passkeyPrf(): bool = true
fn passkeyAttestation(): string = "direct"
fn passkeyMay(about: PasskeyAbout): bool = !about.backup
```

| | |
|---|---|
| `passkeyMax(user)` | How many passkeys that account may keep. `0`, the default: any number. One more is refused as it is begun and as it is finished (two begun at once are not both kept), with the kind `"limited"`. |
| `passkeyPrf()` | Whether each passkey is asked for a [PRF output](#a-key-from-a-passkey-the-prf-extension). The back end makes a salt of 32 random bytes as the passkey is begun, keeps it with the passkey, and says it again with every challenge to someone it knows (signed in, or owing a second factor): `extensions.prf` is in the options, and the page does nothing more than hand them to `passkey.create` and `passkey.get`. The output itself stays in the page. |
| `passkeyAttestation()` | The attestation asked for: `"none"` (the default), `"indirect"`, `"direct"`, `"enterprise"`. |
| `passkeyMay(about)` | Whether this passkey may be kept, asked last, once all else has been checked. `about` is `{user, id, aaguid, fmt, verified, backup, transports, others}`: `verified` is UV, `backup` whether it may be backed up and so be on several devices (a synced passkey, not one bound to a piece of hardware), `others` the account's passkeys so far. A no (or a failure) keeps nothing. |

**The AAGUID** (`aaguid`, written `ea9b8d66-4d01-1d21-3ce4-b6b48cb575d4`) says
which make and model made a passkey, not which one of them: two security
keys of one model say the same, and so it cannot show that two passkeys are
on two authenticators. What does is `excludeCredentials`, which the
extension always says: an authenticator that holds one of the account's
passkeys refuses to make another, so an account's passkeys are on as many
authenticators as there are passkeys (a synced one is on every device of
its owner's). A rule of "two before the account is whole" is `passkeysOf(user)?.length >= 2`.
A browser gives zeros for most security keys' AAGUID unless attestation is
asked for; with `"direct"` it is the authenticator's, and nothing proves it.

With nobody known (a sign-in by a discoverable passkey, no name given)
which passkey will answer is not known either, so no salt is asked with
that challenge. Signed in, the next `passkeySignInBegin()` has it.

### Attestation: asked for, kept, not checked

An attestation statement is the authenticator maker's signature that this
passkey was made inside one of its devices. With `passkeyAttestation()`
other than `"none"` the browser passes it on, and the extension keeps its
format (`fmt`: `"packed"`, `"tpm"`, `"apple"`, …), the statement and the
client data as they came, with the passkey. **None of it is checked**: an
`aaguid` or `fmt` is what whoever made the answer wrote. A policy of
hardware keys only cannot rest on them yet. To check one, Mote would need:

- a reader of each format's statement (`packed` and `fido-u2f` for security
  keys, `tpm` for Windows Hello, `apple`, `android-key`): which bytes are
  signed (the authenticator data and the client data's hash, both kept),
  and what the certificate must say (for `packed`, the AAGUID in its
  extension `1.3.6.1.4.1.45724.1.1.4`);
- a certificate chain checked up to a root: [`crypto.cert`](data.md#crypto)
  reads a certificate and checks nothing, and gives neither the signed
  part nor the extensions; `crypto.verify` has the signatures;
- the roots themselves, per AAGUID: the FIDO Metadata Service's list (a
  signed file, fetched and renewed), or roots the program names for the
  models it takes;
- `verified` by attestation in `PasskeyAbout`, for `passkeyMay` to ask.

Synced passkeys (iCloud Keychain, Google Password Manager) give no
attestation: such a policy turns them away, as `!about.backup` does today
on the authenticator's own word.

### In the page: passkey

A page cannot reach `navigator.credentials` otherwise, so four built-ins
are there for it (`runtime/page/passkey.mote`):

| | |
|---|---|
| `passkey.create(options)?` | A new passkey: `{id, clientData, attestation, transports, authenticator, aaguid, attachment, prf}`. `attachment` is `"platform"` (the device's own: Touch ID, Windows Hello) or `"cross-platform"` (a security key, a phone), `""` where the browser does not say; `aaguid` as above; `authenticator` the authenticator data. |
| `passkey.get(options)?` | A passkey's signature of the challenge: `{id, clientData, authenticator, signature, userHandle, attachment, prf}`. |
| `passkey.supported()` | Whether the browser has passkeys at all. |
| `passkey.prfSupported()?` | Whether the browser can ask a passkey for a PRF output at all. A browser that cannot say (one older than `getClientCapabilities`) counts as yes: whether a given passkey can is `prf.enabled` of what `passkey.create` gave. |

The options are WebAuthn's own
([`PublicKeyCredentialCreationOptions`](https://www.w3.org/TR/webauthn-3/#dictdef-publickeycredentialcreationoptions),
[`…RequestOptions`](https://www.w3.org/TR/webauthn-3/#dictdef-publickeycredentialrequestoptions)),
as the back end made them or as the page writes them: `excludeCredentials`,
`allowCredentials` (`[{id}]`), `authenticatorSelection`, `userVerification`,
`attestation`, `hints`, `timeout`, `extensions`. Every binary value in them
(`challenge`, `user.id`, a credential's `id`, a PRF salt) is base64url text
or `bytes`; what comes back is base64url, but for the PRF's outputs, which
are `bytes`. In `passkey.create`, `userVerification`, `residentKey` and
`attachment` said beside the rest are `authenticatorSelection`'s.

Nothing is checked in the page. A prompt the person closes, or that times
out, fails with the kind `"cancelled"`; a browser with none,
`"unsupported"`; an authenticator that holds one of `excludeCredentials`,
or an address passkeys are not to be had at, `"invalid"`. They are the
page's alone: a worker has no `navigator.credentials`, and on the back end
they are refused (`H092`): a passkey is the person's device's. Passkeys
need a secure address (https, or `localhost`).

### A key from a passkey: the PRF extension

The PRF extension (CTAP2 `hmac-secret`) has a passkey make 32 bytes from a
salt: the same bytes for the same passkey and salt every time, others for
any other, and only after it checked it was the person where
`userVerification` is `"required"`. It is a key that is kept nowhere: a
vault wraps what the device remembers under it.

```text
extensions: {prf: {eval: {first: salt}}}                      one salt, whichever passkey answers
extensions: {prf: {eval: {first: salt, second: other}}}       two outputs (to change a salt in one touch)
extensions: {prf: {evalByCredential: {[id]: {first: salt}}}}  passkey.get: each passkey its own salt
```

What it gave is `prf` of the result: `{enabled, first, second}` from
`passkey.create` (`enabled`: this passkey can; some authenticators give
`first` as it is made, others only when next used, so ask again where it is
`none`), `{first, second}` from `passkey.get`. `first` and `second` are
`bytes`, or `none` where nothing was asked or the authenticator has no PRF.

**The output is a secret**, and the result is made so that it does not
travel by accident: `prf` and its two outputs are not enumerable. A result
handed whole to a `server fn` (`passkeyRegisterFinish(handle, made, "")`),
written with `JSON.stringify`, spread into another (`{...made}`), logged or
put in a state goes without them; only `made.prf.first`, said outright,
reaches them. Nothing in Mote writes them to a log or a failure. Where
they go from there is the program's: not to `persist`, not to `store`, not
to a `server fn`; derive the key that is needed
([`crypto.hkdf`](data.md#crypto)) and let the output go.

### Passkeys with no back end

`passkey.create` and `passkey.get` need no `server fn`: a page that keeps a
key under a passkey makes and asks its passkeys itself, sends nothing
anywhere and checks nothing, and uses only the PRF output. What it does not
say has a default: a `challenge` of 32 random bytes, `rp` the page's host,
`user.id` 16 random bytes, `pubKeyCredParams` ES256, EdDSA and RS256.

```mote
// docs: whole
app "Vault"

// (The salt and the ids are not secrets: they are kept with the wrapped key.)
state salt = ""
state ids: string[] = []
state said = ""

// What the vault would wrap its device key under. It is not kept, and not shown.
fn wrapKey(out: bytes?): bytes
  if out == none fail("That passkey gives no key (it has no PRF).", {kind: "invalid"})?
  return crypto.hkdf(out, {salt: "vault/v1", info: "device-wrap", length: 32})?

// One more authenticator: verification required, nothing left on a security key, never the
// same authenticator twice.
action enroll
  if salt == "" salt = (bytes.hex(crypto.random(32))?).base64url()
  let made = passkey.create({user: {name: "Vault key"}, userVerification: "required", residentKey: "discouraged", attestation: "none", excludeCredentials: ids.map(id => ({id})), extensions: {prf: {eval: {first: salt}}}})?
  if !made.prf.enabled fail("This authenticator cannot protect a key (it has no PRF).", {kind: "invalid"})?
  // (Some give the output as the passkey is made; the others at a first touch.)
  let out = made.prf.first ?? (passkey.get({allowCredentials: [{id: made.id}], userVerification: "required", extensions: {prf: {eval: {first: salt}}}})?).prf.first
  let key = wrapKey(out)?
  ids = [...ids, made.id]
  said = `${ids.length} registered (${made.attachment == "cross-platform" ? "a security key" : "this device"}), a key of ${key.length} bytes`

// One touch of any of them.
action unlock
  let got = passkey.get({allowCredentials: ids.map(id => ({id})), userVerification: "required", extensions: {prf: {eval: {first: salt}}}})?
  let key = wrapKey(got.prf.first)?
  said = `unlocked by passkey ${ids.indexOf(got.id) + 1}, a key of ${key.length} bytes`

column gap=8 padding=16
  button "Add a passkey" press=enroll
  button "Unlock" press=unlock
  text `${said}${failure(enroll) ?? ""}${failure(unlock) ?? ""}`
```

A record such a vault keeps (a device key wrapped once per passkey under a
key HKDF makes of that passkey's PRF output, an escrow of it under the vault
key, the secrets sealed under it, each with
[`crypto.aes`](data.md#keys-of-the-pages-own) and `crypto.hkdf`) is
written in Mote in `tests/passkey/device.mote`, where it round-trips.

## Tested

- `tests/all.sh real_totp`: RFC 4226 appendix D and RFC 6238 appendix B
  (SHA-1, SHA-256, SHA-512), turning it on, a password that owes it, a code
  taken once, the steps around now, recovery codes, ten wrong codes,
  `secondFactor(10)` before and after ten minutes; then QR codes of 1 to 200
  characters (versions 1 to 10) read back in Chrome by Mote's reader and by
  the browser's own.
- `tests/all.sh real_passkey`: a pretend authenticator written in Mote
  (ES256, RS256, EdDSA), and every answer made to be refused (another
  origin, another RP ID, another challenge, a challenge used twice or too
  late, nobody there, no UV, another key's signature, a counter that went
  back, another's user handle, a create for a get); then the same page in
  Chrome with its virtual authenticator (CTAP2), through `passkey.create`
  and `passkey.get`: made, signed in with, a call that asks for a factor.
  The WebAuthn specification's own examples were not to hand: Chrome's
  authenticator is the check that shares no code with this one.
- `tests/all.sh real_passkey_prf`: the device record round-tripped (`mote
  test`, an authenticator's PRF written out as HMAC-SHA-256); the extension's tests under a
  program that says `passkeyMax` 2, `passkeyPrf`, `passkeyAttestation`
  `"direct"` and a `passkeyMay` that refuses one AAGUID; then Chrome with
  two virtual authenticators that have the PRF, one the device's and one a
  security key, in a page with no back end (served as files) and in one
  with it: two passkeys made, an assertion answered by either, the same key
  from the same passkey and salt each time, another for another salt,
  `evalByCredential`, `second`, an authenticator not let make a second,
  a third passkey refused, the PRF output absent from what the back end is
  sent and from its log.
- Not met: a phone, a security key, iCloud Keychain or Google Password
  Manager. To check one, serve the page over https at its domain (passkeys
  need a secure origin; `localhost` counts), set `PASSKEY_RP_ID`, make one
  and sign in with it, and see `passkeyList()`.
