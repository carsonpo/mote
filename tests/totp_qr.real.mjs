// tests/totp/qr/app.mote: each QR code extensions/totp/qr.mote writes, read back by Mote's
// reader and by the browser's.
export default async (page) => {
  await page.click("#read");
  for (let i = 0; i < 200 && (await page.eval(`document.querySelector("#done").textContent`)) != "1"; i++) await page.sleep(50);
  return (await page.eval(`document.querySelector("#said").textContent`)).split("\n");
};
