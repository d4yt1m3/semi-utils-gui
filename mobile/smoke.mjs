import { chromium, webkit } from "playwright";
import { pathToFileURL } from "node:url";
import assert from "node:assert/strict";

for (const engine of [chromium, webkit]) {
  const browser = await engine.launch();
  try {
    const page = await browser.newPage({ viewport: {width: 375, height: 720} });
    page.setDefaultTimeout(10000);
    page.on("pageerror", error => console.error(error));
    page.on("console", event => console.log(event.text()));
    await page.goto(pathToFileURL(process.cwd() + "/www/index.html").href);
    await page.evaluate(() => {
      window.SemiNative = {save: data => { window.saved = data; window.exportResult("已保存"); }};
    });
    const portrait = await page.evaluate(() => {
      const c = document.createElement("canvas");
      c.width = 400; c.height = 600;
      const ctx = c.getContext("2d");
      ctx.fillStyle = "red"; ctx.fillRect(0,0,400,300);
      ctx.fillStyle = "blue"; ctx.fillRect(0,300,400,300);
      return c.toDataURL("image/jpeg").split(",")[1];
    });
    const { readFile } = await import("node:fs/promises");
    await page.locator("#pick").setInputFiles([
      {name:"sample.jpg", mimeType:"image/jpeg", buffer:await readFile("../static/standard1.jpeg")},
      {name:"portrait.jpg", mimeType:"image/jpeg", buffer:Buffer.from(portrait, "base64")},
    ]);
    const ready = () => page.waitForSelector("#save:enabled");
    await ready();
    await page.click('[data-mode="dark"]');
    await ready();
    await page.click('[data-mode="camera"]');
    await page.selectOption("#model", "fujifilm_x_t3");
    await ready();
    const size = () => page.locator("canvas").evaluate(c => [c.width,c.height]);
    const [w,h] = await size();
    assert(h > w);
    await page.screenshot({path:engine.name() + "-landscape.png"});
    await page.click("#next");
    await ready();
    const [width,height] = await size();
    assert(width > height);
    const colors = await page.locator("canvas").evaluate(c => {
      const at = (x,y) => c.getContext("2d").getImageData(x,y,1,1).data;
      return [at(774,800)[0], at(774,1200)[2], at(c.width-5,10)[0], at(c.width-5,c.height-10)[2]];
    });
    assert(colors.every(v => v > 230));
    await page.screenshot({path:engine.name() + "-portrait.png"});
    await page.click("#save");
    assert(await page.evaluate(() => window.saved.startsWith("/9j/")));
    await page.uncheck("#pair");
    assert.deepEqual(await size(), [1208,1720]);
    await page.setViewportSize({width:720,height:375});
    assert(await page.evaluate(() => document.body.scrollWidth <= innerWidth));
    console.log(engine.name(), "OK");
  } finally { await browser.close(); }
}
