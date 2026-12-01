// tests/passkey/local.mote in Chrome: a page with no back end, and two virtual authenticators
// that have the PRF (CTAP2 hmac-secret), one of the device and one a security key. Two passkeys
// made as a vault makes them, an assertion answered by either, and each time the same key for the
// same salt. Only the authenticator the test lets answer is present (the other waits).
export default async (page) => {
  const out = [];
  const text = (id) => page.eval(`document.querySelector("#${id}").textContent`);
  const ask = async (method, params) => { const a = await page.send(method, params); if (a.error) throw Error(`${method}: ${a.error.message}`); return a.result; };
  // Presses, and waits for the action to end (#runs) or to fail (#failed).
  const press = async (id, tries = 200) => {
    const runs = await text("runs"), failed = await text("failed");
    await page.click(`#${id}`);
    for (let i = 0; i < tries && (await text("runs")) == runs && (await text("failed")) == failed; i++) await page.sleep(50);
    return (await text("runs")) != runs ? text("said") : (await text("failed")) != failed ? `failed: ${await text("failed")}` : "nothing happened";
  };
  await page.send("WebAuthn.enable", {});
  const common = { protocol: "ctap2", ctap2Version: "ctap2_1", hasUserVerification: true, isUserVerified: true, hasPrf: true, automaticPresenceSimulation: false };
  const inner = (await ask("WebAuthn.addVirtualAuthenticator", { options: { ...common, transport: "internal", hasResidentKey: true } })).authenticatorId;
  const key = (await ask("WebAuthn.addVirtualAuthenticator", { options: { ...common, transport: "usb", hasResidentKey: false } })).authenticatorId;
  const only = async (which) => {
    await ask("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: inner, enabled: which == inner });
    await ask("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: key, enabled: which == key });
  };
  await page.click("#look");
  for (let i = 0; i < 100 && !(await text("can")); i++) await page.sleep(50);
  out.push(`the browser can ask for a PRF: ${await text("can")}`);

  await only(inner);
  out.push(await press("enroll"));
  await only(key);
  out.push(await press("enroll"));
  const held = async (id) => (await ask("WebAuthn.getCredentials", { authenticatorId: id })).credentials;
  out.push(`the device holds ${(await held(inner)).length}, the key ${(await held(key)).length}; discoverable: ${[...(await held(inner)), ...(await held(key))].map((c) => c.isResidentCredential).join(", ")}`);

  for (const [name, which] of [["the device", inner], ["the key", key], ["the device", inner], ["the key", key]]) {
    await only(which);
    out.push(`unlock by ${name}: ${await press("unlock")}`);
  }
  await only(inner);
  out.push(`each its salt, by the device: ${await press("each")}`);
  await only(key);
  out.push(`each its salt, by the key: ${await press("each")}`);
  out.push(`two salts: ${await press("two")}`);
  out.push(`${await press("plain")}`);

  // The authenticator that holds one already makes no second: never one twice.
  out.push(`the key again: ${await press("enroll")}`);
  // A person who does not show it is them: nothing given, and nothing said of any key.
  await ask("WebAuthn.setUserVerified", { authenticatorId: key, isUserVerified: false });
  out.push(`not verified: ${(await press("unlock")).replace("a passkey of this device is there already", "")}`);
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: inner });
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: key });
  return out;
};

