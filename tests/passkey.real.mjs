// tests/passkey/unit.mote as a page, in Chrome with its virtual authenticator (the browser's
// own WebAuthn, CBOR, COSE and signatures: none of Mote's): a passkey made, the person signed
// out, signed in with it, and a call that asks for a second factor answered by it.
export default async (page) => {
  const out = [];
  const text = (id) => page.eval(`document.querySelector("#${id}").textContent`);
  const wait = async (id, want, tries = 100) => {
    for (let i = 0; i < tries && !(await text(id)).includes(want); i++) await page.sleep(50);
    return text(id);
  };
  await page.send("WebAuthn.enable", {});

  // (A protocol answer is {id, result} or {id, error}.)
  const ask = async (method, params) => { const a = await page.send(method, params); if (a.error) throw Error(`${method}: ${a.error.message}`); return a.result; };
  const made = await ask("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true } });
  out.push(`passkeys here: ${await text("supported")}`);
  await page.eval(`(()=>{const e=document.querySelector("#email");e.value="ada@shop.test";e.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  await page.click("#join");
  out.push(`joined: ${await wait("who", "ada")}`);
  await page.click("#add");
  out.push(`a passkey: ${await wait("said", "added")}`);
  const creds = await ask("WebAuthn.getCredentials", { authenticatorId: made.authenticatorId });
  out.push(`the authenticator holds ${creds.credentials.length} passkey, resident: ${creds.credentials[0]?.isResidentCredential}, for ${creds.credentials[0]?.rpId}`);
  await page.click("#leave");
  out.push(`signed out: ${await wait("who", "nobody")}`);
  await page.click("#enter");
  out.push(`signed in with it: ${await wait("who", "ada")}`);
  await page.click("#pay");
  out.push(`a call that asks for a second factor: ${await wait("said", "paid")}`);
  const after = await ask("WebAuthn.getCredentials", { authenticatorId: made.authenticatorId });
  out.push(`its counter now: ${after.credentials[0]?.signCount}`);
  // The person turns it away: no passkey given.
  await page.click("#leave");
  await wait("who", "nobody");
  await ask("WebAuthn.setUserVerified", { authenticatorId: made.authenticatorId, isUserVerified: false });
  await page.click("#enter");
  out.push(`a passkey that does not check it is them: ${await wait("said", "could not")}`);
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: made.authenticatorId });
  await page.click("#enter");
  out.push(`no authenticator at all: ${await wait("said", "no passkey", 300)}`);
  return out;
};
