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
| `passkeyList()`, `passkeyRemove(id)` | Theirs; taking one away asks for a factor in the last five minutes. |

What the back end checks, every byte (WebAuthn Level 2, 7.1 and 7.2): the
client data's `type`, `challenge` (made here, five minutes, once) and
`origin` (never another site's frame); the authenticator data's hash of the
RP ID, its flags (UP; UV to sign in), its counter (one that goes back is a
copied passkey, refused and said in the log); the public key from its COSE
form (ES256, RS256, EdDSA: [`cbor`](data.md#cbor)); the signature over the
authenticator data and the client data's hash (ECDSA in DER:
[`der: true`](data.md#signatures-with-a-key-pair)); the user handle.
Attestation is not asked for (`"none"`): no statement about the device is
checked or kept.

### In the page: passkey

A page cannot reach `navigator.credentials` otherwise, so three built-ins
are there for it (`runtime/page/passkey.mote`):

| | |
|---|---|
| `passkey.create(options)` | A new passkey for the options the back end made: `{id, clientData, attestation, transports}`. |
| `passkey.get(options)` | A passkey's signature of the back end's challenge: `{id, clientData, authenticator, signature, userHandle}`. |
| `passkey.supported()` | Whether the browser has passkeys at all. |

Every binary value goes both ways in base64url; nothing is checked in the
page. A prompt the person closes, or that times out, fails with the kind
`"cancelled"`; a browser with none, `"unsupported"`. On the back end they
are refused (`H092`): a passkey is the person's device's.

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
- Not met: a phone, a security key, iCloud Keychain or Google Password
  Manager. To check one, serve the page over https at its domain (passkeys
  need a secure origin; `localhost` counts), set `PASSKEY_RP_ID`, make one
  and sign in with it, and see `passkeyList()`.
