"use strict";
const $ = id => document.getElementById(id);
const canvas = document.querySelector("canvas");
const ctx = canvas.getContext("2d");
const profiles = window.cameras.slice().sort((a,b) => a.model.localeCompare(b.model));
for (const p of profiles) $("model").add(new Option(p.model, p.slug));

let files = [], index = 0, mode = "white", photo, metadata, revision = 0, ready = false;
let lastBody, saving = false;
const captions = new WeakMap();
const message = text => { $("status").textContent = text; };
const refreshSave = () => { $("save").disabled = !ready || saving; };
const normalize = text => (text || "").toUpperCase().replace(/[_ ]+/g, " ").trim();
function cameraFor(model) {
  const name = normalize(model);
  return profiles.find(p => [p.model, ...p.exif.model_patterns].some(key => normalize(key) === name));
}
function caption() {
  const { Model, FocalLength, FNumber, ExposureTime, ISO } = metadata;
  return $("caption").value.trim() || [Model, FocalLength && Math.round(FocalLength) + "mm",
    FNumber && "f/" + FNumber, ExposureTime && (ExposureTime < 1 ? "1/" + Math.round(1/ExposureTime) : ExposureTime) + "s",
    ISO && "ISO " + ISO].filter(Boolean).join("   ·   ") || files[index].name.replace(/\.[^.]+$/, "");
}

async function loadBody(profile) {
  if (lastBody?.slug === profile.slug) return lastBody.image;
  const script = document.createElement("script");
  const image = new Image();
  try {
    await new Promise((resolve, reject) => {
      script.onload = () => {
        image.src = window.bodyData;
        delete window.bodyData;
        resolve();
      };
      script.onerror = () => reject(Error("机身资源加载失败"));
      script.src = "bodies/" + profile.slug + ".js";
      document.head.append(script);
    });
    await image.decode();
    lastBody = {slug:profile.slug, image};
    return image;
  } finally { script.remove(); }
}

function paper(w, h, dark = false) {
  canvas.width = w;
  canvas.height = h;
  ctx.fillStyle = dark ? "#17181a" : "#f8f7f3";
  ctx.fillRect(0, 0, w, h);
}
function textLine(x, y, w, size, dark = false) {
  ctx.font = "500 " + size + "px sans-serif";
  ctx.fillStyle = dark ? "#f9f9f9" : "#343435";
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  ctx.fillText(caption(), x, y, w);
}
function drawCamera(p, body) {
  const portrait = photo.naturalHeight > photo.naturalWidth;
  const w = portrait ? p.height : p.width, h = portrait ? p.width : p.height;
  const margin = Math.round(p.width * .06);
  const cw = w + margin * 2, ch = h + margin * 2;
  const gap = Math.round(p.width * .025);
  const ratio = photo.naturalWidth / photo.naturalHeight;
  const pair = $("pair").checked;
  const pw = portrait ? Math.round(ch * ratio) : cw;
  const ph = portrait ? ch : Math.round(cw / ratio);
  paper(cw + (portrait && pair ? pw + gap : 0), ch + (!portrait && pair ? ph + gap : 0));
  ctx.save();
  ctx.translate(margin, margin);
  ctx.save();
  if (portrait) { ctx.translate(0, h); ctx.rotate(-Math.PI / 2); }
  ctx.drawImage(body, 0, 0);
  ctx.restore();
  const xs = p.screen_quad.map(point => point[0]), ys = p.screen_quad.map(point => point[1]);
  const left = Math.min(...xs), top = Math.min(...ys);
  const x = portrait ? top : left, y = portrait ? p.width - Math.max(...xs) : top;
  const sw = Math.max(...xs) - left, sh = Math.max(...ys) - top;
  const a = portrait ? sh : sw, b = portrait ? sw : sh;
  ctx.beginPath();
  if (ctx.roundRect) ctx.roundRect(x, y, a, b, p.screen_radius || 0);
  else ctx.rect(x, y, a, b);
  ctx.clip();
  ctx.fillStyle = "#000";
  ctx.fillRect(x, y, a, b);
  const fit = $("fit").value === "contain" ? Math.min : Math.max;
  const scale = fit(a / photo.naturalWidth, b / photo.naturalHeight);
  const dw = photo.naturalWidth * scale, dh = photo.naturalHeight * scale;
  ctx.drawImage(photo, x + (a - dw)/2, y + (b - dh)/2, dw, dh);
  ctx.restore();
  textLine(cw/2, ch - margin/2, w, Math.round(margin * .38));
  if (pair) ctx.drawImage(photo, portrait ? cw + gap : 0, portrait ? 0 : ch + gap, pw, ph);
}

async function render() {
  if (!photo) return;
  const token = ++revision;
  ready = false;
  refreshSave();
  message("");
  canvas.hidden = true;
  $("original").hidden = true;
  try {
    if (mode === "camera") {
      const profile = profiles.find(p => p.slug === $("model").value) || cameraFor(metadata.Model);
      if (!profile) {
        $("original").hidden = false;
        message("未识别到机型，请选择机身");
        return;
      }
      const image = await loadBody(profile);
      if (token !== revision) return;
      drawCamera(profile, image);
    } else {
      // Reserve space for the caption and frame within a 16 MP canvas.
      const scale = Math.min(1, 3840 / Math.max(photo.naturalWidth, photo.naturalHeight),
        Math.sqrt(15500000 / ((photo.naturalWidth * 1.07) * (photo.naturalHeight + photo.naturalWidth * .14))));
      const w = Math.max(1, Math.round(photo.naturalWidth*scale));
      const h = Math.max(1, Math.round(photo.naturalHeight*scale));
      const band = Math.max(1, Math.round(w * .105));
      const margin = mode === "dark" ? Math.round(w * .035) : 0;
      paper(w + margin*2, h + margin + band, mode === "dark");
      ctx.drawImage(photo, margin, margin, w, h);
      textLine(canvas.width/2, margin+h+band/2, w*.93, Math.max(1, Math.round(w*.026)), mode === "dark");
    }
    canvas.hidden = false;
    ready = true;
  } catch (error) {
    if (token === revision) message("预览失败 · " + error.message);
  }
  refreshSave();
}

async function selectPhoto(i) {
  const token = ++revision;
  index = i;
  ready = false;
  refreshSave();
  photo = null;
  $("caption").value = captions.get(files[i]) || "";
  $("caption").placeholder = "使用照片参数";
  $("empty").hidden = true;
  $("tools").hidden = false;
  canvas.hidden = $("original").hidden = true;
  $("count").textContent = (i+1) + " / " + files.length;
  $("prev").disabled = $("next").disabled = files.length === 1;
  message("正在读取照片…");
  const file = files[i], url = URL.createObjectURL(file);
  const image = new Image();
  try {
    image.src = url;
    const [, data] = await Promise.all([image.decode(), exifr.parse(file).catch(() => null)]);
    if (token !== revision) return;
    metadata = data || {};
    photo = image;
    $("original").replaceWith(image);
    image.id = "original";
    image.alt = "原图";
    image.hidden = true;
    $("caption").placeholder = caption();
    const detected = cameraFor(metadata.Model);
    $("model").options[0].text = detected ? "自动 · " + detected.model : "按照片识别";
    await render();
  } catch {
    if (token === revision) message("无法读取照片，请选择 JPEG 或 PNG");
  } finally { URL.revokeObjectURL(url); }
}

$("add").onclick = $("empty").onclick = () => $("pick").click();
$("pick").onchange = event => {
  if (!event.target.files.length) return;
  files = Array.from(event.target.files);
  event.target.value = "";
  selectPhoto(0);
};
$("prev").onclick = () => selectPhoto((index + files.length - 1) % files.length);
$("next").onclick = () => selectPhoto((index + 1) % files.length);
for (const button of document.querySelectorAll("[data-mode]")) {
  button.onclick = () => {
    mode = button.dataset.mode;
    for (const b of document.querySelectorAll("[data-mode]")) b.setAttribute("aria-pressed", String(b === button));
    $("camera").hidden = mode !== "camera";
    render();
  };
}
for (const id of ["model", "fit", "pair"]) $(id).oninput = render;
$("caption").oninput = () => {
  captions.set(files[index], $("caption").value);
  render();
};
$("compare").onpointerdown = event => {
  if (!ready) return;
  event.currentTarget.setPointerCapture(event.pointerId);
  canvas.hidden = true;
  $("original").hidden = false;
};
$("compare").onlostpointercapture = () => {
  if (ready) { canvas.hidden = false; $("original").hidden = true; }
};
window.exportResult = result => {
  saving = false;
  refreshSave();
  message(result);
};
$("save").onclick = () => {
  if (!ready || saving) return;
  saving = true;
  refreshSave();
  message("正在导出…");
  try {
    const jpeg = canvas.toDataURL("image/jpeg", .94);
    if (!jpeg.startsWith("data:image/jpeg;base64,")) throw Error();
    const payload = jpeg.split(",")[1];
    if (window.webkit?.messageHandlers?.save) window.webkit.messageHandlers.save.postMessage(payload);
    else if (window.SemiNative) window.SemiNative.save(payload);
    else {
      const link = document.createElement("a");
      link.download = "Semi-" + Date.now() + ".jpg";
      link.href = jpeg;
      link.click();
      window.exportResult("已请求下载");
    }
  } catch { window.exportResult("无法导出，请换一张较小的照片重试"); }
};
