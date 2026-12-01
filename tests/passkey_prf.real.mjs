// tests/passkey/prf.mote in Chrome: a page WITH a back end that checks every passkey, keeps at
// most two an account and each one's PRF salt, and two virtual authenticators that have the
// PRF (CTAP2 hmac-secret). Two passkeys made, a sign-in paid by either, and each time the page
// has the same key from the same passkey; the back end is never sent it. Only the
// authenticator the test lets answer is present (the other waits).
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
  const common = { protocol: "ctap2", ctap2Version: "ctap2_1", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, automaticPresenceSimulation: false };
  const inner = (await ask("WebAuthn.addVirtualAuthenticator", { options: { ...common, transport: "internal" } })).authenticatorId;
  const key = (await ask("WebAuthn.addVirtualAuthenticator", { options: { ...common, transport: "usb" } })).authenticatorId;
  const only = async (which) => {
    await ask("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: inner, enabled: which == inner });
    await ask("WebAuthn.setAutomaticPresenceSimulation", { authenticatorId: key, enabled: which == key });
  };
  await page.eval(`(()=>{const e=document.querySelector("#email");e.value="ada@shop.test";e.dispatchEvent(new Event("input",{bubbles:true}))})()`);
  await press("join");
  out.push(`joined: ${await text("who")}`);
  await only(inner);
  out.push(await press("add"));
  await only(key);
  out.push(await press("add"));
  out.push(`a third: ${await press("add")}`);
  out.push(`kept: ${await press("list")}`);
  for (const [name, which] of [["the key", key], ["the device", inner], ["the key", key]]) {
    await press("leave");
    await only(which);
    out.push(`signed out: ${await text("who")}; by ${name}: ${await press("enter")}; now ${await text("who")}`);
  }
  out.push(`a call that asks for a second factor: ${await press("pay")}`);
  await press("leave");
  await only(inner);
  out.push(`${await press("any")}; now ${await text("who")}`);
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: inner });
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: key });
  return out;
};
