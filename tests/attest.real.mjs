// tests/attest/real.mote in Chrome, with its virtual authenticators (CDP WebAuthn): what a
// browser's own registration gives with attestation "direct", checked by extensions/passkey.
// A security key (CTAP2 over USB), its chain shown and its top trusted as the root of its
// make and model, then another of it attested; a U2F key; the device's own (internal); and an
// account under a policy of security keys only, which refuses what is not attested and takes
// what is. Only the authenticator the test lets answer is present (the others wait).
export default async (page) => {
  const out = [];
  const text = (id) => page.eval(`document.querySelector("#${id}").textContent`);
  const ask = async (method, params) => { const a = await page.send(method, params); if (a.error) throw Error(`${method}: ${a.error.message}`); return a.result; };
  const press = async (id, tries = 200) => {
    const runs = await text("runs"), failed = await text("failed");
    await page.click(`#${id}`);
    for (let i = 0; i < tries && (await text("runs")) == runs && (await text("failed")) == failed; i++) await page.sleep(50);
    return (await text("runs")) != runs ? text("said") : (await text("failed")) != failed ? `failed: ${await text("failed")}` : "nothing happened";
  };
  await page.send("WebAuthn.enable", {});
  const made = [];
  const add = async (options) => {
    const id = (await ask("WebAuthn.addVirtualAuthenticator", { options: { hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: false, ...options } })).authenticatorId;
    made.push(id);
    return id;
  };
  const key = await add({ protocol: "ctap2", ctap2Version: "ctap2_1", transport: "usb", hasResidentKey: true });
  const key2 = await add({ protocol: "ctap2", ctap2Version: "ctap2_1", transport: "usb", hasResidentKey: true });
  const u2f = await add({ protocol: "u2f", transport: "usb", hasUserVerification: false, isUserVerified: false });
  // (The device's own, a synced passkey: backup eligible and backed up, the flags BE and BS.)
  const inner = await add({ protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, defaultBackupEligibility: true, defaultBackupState: true });
  const only = async (which) => {
    for (const id of made) await ask("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: id, enabled: id == which });
  };
  const join = async (email) => {
    await press("leave");
    await page.eval(`(()=>{const e=document.querySelector("#email");e.value=${JSON.stringify(email)};e.dispatchEvent(new Event("input",{bubbles:true}))})()`);
    await press("join");
    out.push(`joined: ${await text("who")}`);
  };
  await join("ada@keys.test");
  await only(key);
  out.push(`a security key, no root named: ${await press("add")}`);
  out.push(`its chain: ${await press("chain")}`);
  out.push(await press("trust"));
  await only(key2);
  out.push(`another of its model: ${await press("add")}`);
  await only(u2f);
  out.push(`a U2F key: ${await press("add")}`);
  out.push(`its chain: ${await press("chain")}`);
  await only(inner);
  out.push(`the device's own: ${await press("add")}`);
  await join("bo@keys.test");
  out.push(await press("strict"));
  await only(inner);
  out.push(`the device's own: ${await press("add")}`);
  await only(u2f);
  out.push(`a U2F key, no root named for it: ${await press("add")}`);
  await only(key2);
  out.push(`a security key of the trusted model: ${await press("add")}`);
  for (const id of made) await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: id });
  return out;
};
