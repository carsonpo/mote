// Uses the perf bench page under `mote dev`, so that the page has something
// to report; tests/all.sh then asks `mote check --perf` what it heard.
export default async (page) => {
  await page.click("#go");
  for (let i = 0; i < 100 && (await page.eval(`document.querySelector('#n').textContent`)) == "0"; i++) await page.sleep(50);
  // The page posts its timings once a second.
  await page.sleep(1400);
  return ["the page ran: total " + (await page.eval(`document.querySelector('#total').textContent`)) + ", n " + (await page.eval(`document.querySelector('#n').textContent`))];
};
