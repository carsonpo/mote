// tests/passkey/missing.mote in Chrome, with a virtual authenticator that has the PRF: first as
// it is (the output given as the passkey is made), then as a browser and authenticator that give
// none at creation (`prf.results` taken out of what a creation gives, before the page loads:
// the PRF is enabled, its output comes at the first use). Each time the output is handed to a
// fn on the page and to one in a worker, and comes back.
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
  const auth = (await ask("WebAuthn.addVirtualAuthenticator", { options: { protocol: "ctap2", ctap2Version: "ctap2_1", transport: "internal", hasResidentKey: true, hasUserVerification: true, isUserVerified: true, hasPrf: true, automaticPresenceSimulation: true } })).authenticatorId;
  out.push(`the output given at creation: ${await press("enroll")}`);
  await ask("Page.addScriptToEvaluateOnNewDocument", {
    source: `(()=>{const g=PublicKeyCredential.prototype.getClientExtensionResults;PublicKeyCredential.prototype.getClientExtensionResults=function(){const r=g.call(this);if(this.response instanceof AuthenticatorAttestationResponse&&r.prf){const{results,...rest}=r.prf;return{...r,prf:{...rest,enabled:true}}}return r}})()`,
  });
  await page.reload();
  for (let i = 0; i < 100 && !(await page.eval(`!!document.querySelector("#enroll")`)); i++) await page.sleep(50);
  out.push(`none given at creation: ${await press("enroll")}`);
  await ask("WebAuthn.removeVirtualAuthenticator", { authenticatorId: auth });
  return out;
};
