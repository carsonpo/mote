# passkey

Passkeys (WebAuthn), checked on the back end: a way in that is both
factors, and a second factor after a password. The page's half is built
into Mote (`passkey.create`, `passkey.get`). The whole of it is
[docs/second-factor.md](../../docs/second-factor.md#passkeys).

```text
use "pkg:passkey/passkey.mote"

button "Sign in with a passkey" press=passkeySignIn
button "Add a passkey" press=passkeyAdd
```

Settings, each optional: `PASSKEY_RP_ID`, `PASSKEY_ORIGINS`, `PASSKEY_NAME`.

Covered: registration and assertion (ES256, RS256, EdDSA), discoverable
sign-in, counters, the user handle, a second factor, taking one away.
Left out: attestation (it is not asked for, and nothing about the device
is trusted or kept), conditional mediation (autofill), the hybrid flow's
own settings (a phone by QR is the browser's), extensions such as PRF and
large blobs. Tested with `tests/all.sh real_passkey`, by a pretend
authenticator and by Chrome's virtual one; no phone or security key has
been tried.
