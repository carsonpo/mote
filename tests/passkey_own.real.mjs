// tests/passkey/own.mote in Chrome with its virtual authenticator: a program with a sign-in of
// its own, checking passkeys with extensions/passkey's check.mote alone. A passkey made and
// used through the browser's own WebAuthn; its answer sent as someone with no account, and
// sent twice: each refused the same way, and no answer the page was given names the cause.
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
  // Every refusal the back end gives the page, kept as text.
  await page.eval(`(()=>{const f=window.fetch;window.answers=[];window.fetch=async(...a)=>{const r=await f(...a);try{if(!r.ok)window.answers.push(await r.clone().text())}catch{}return r}})()`);
  await page.send("WebAuthn.enable", {});
  const made = await ask("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, automaticPresenceSimulation: true } });
  out.push(`made: ${await press("make")}`);
  out.push(`used: ${await press("use")}`);
  out.push(`used again: ${await press("use")}`);
  out.push(`its answer as someone with no account: ${await press("as")}`);
  out.push(`one answer twice: ${await press("twice")}`);
  const creds = await ask("WebAuthn.getCredentials", { authenticatorId: made.authenticatorId });
  out.push(`the authenticator's counter: ${creds.credentials[0]?.signCount}`);
  const answers = await page.eval(`window.answers.join("\\n")`);
  out.push(`refusals the page was given: ${answers.split("\n").filter(Boolean).length}`);
  out.push(`refusals that name a cause: ${["signature", "challenge", "counter", "handle", "origin"].filter((w) => answers.includes(w)).join(", ") || "none"}`);
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: made.authenticatorId });
  return out;
};
