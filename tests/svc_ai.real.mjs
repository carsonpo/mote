// AiChat (extensions/ai/chat.mote), the kit's chat parts over the ai extension, in a browser:
// sign in, ask, and the reply streams into the page from the stand-in model, a tool and all.
export default async (page) => {
  const out = [];
  const q = (js) => page.eval(js);
  const until = async (js, n = 250) => { for (let i = 0; i < n && !(await q(js)); i++) await page.sleep(20); return q(js); };
  await page.sleep(300);
  await page.click("#in");
  await until(`document.getElementById("me").textContent.includes("@")`);
  out.push(`signed in: ${await q(`document.getElementById("me").textContent`)}`);
  const ask = async (text) => {
    await page.click("textarea");
    await page.type(text);
    await page.key("Enter");
  };
  await ask("What is the weather in Paris?");
  await until(`document.body.innerText.includes("It is 18°C in Paris.")`);
  out.push(`asked; the thread reads: ${JSON.stringify(await q(`[...document.querySelectorAll("[data-from], .message, [role=log] *")].length > 0 ? document.querySelector("[role=log]")?.innerText ?? document.body.innerText : document.body.innerText`))}`);
  out.push(`the box is empty again: ${await q(`document.querySelector("textarea").value === ""`)}`);
  await ask("hello again");
  await until(`document.body.innerText.includes("You said: hello again")`);
  out.push(`a second turn: ${await q(`document.body.innerText.includes("You said: hello again")`)}`);
  return out;
};
