import { JSDOM } from "jsdom";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REPO = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");
const BASE = process.env.BANU_BASE || "http://127.0.0.1:3000";

const errors = [];
const dom = new JSDOM(fs.readFileSync(path.join(REPO, "web/index.html"), "utf8"), {
  url: BASE + "/web/",
  runScripts: "outside-only",
  pretendToBeVisual: true,
});
const { window } = dom;
window.addEventListener("error", (e) => errors.push("window: " + e.message));
const origError = console.error;
console.error = (...a) => errors.push("console.error: " + a.join(" "));

// Minimal browser API surface the app needs.
const served = new Map();
const fetcher = async (url, opts = {}) => {
  const u = String(url);
  if (served.has(u)) return served.get(u).clone();
  const res = await fetch(BASE + u, opts);
  return res;
};
window.fetch = async (url, opts = {}) => {
  const res = await fetcher(url, opts);
  const copy = res.clone();
  served.set(String(url), copy);
  return res;
};
window.HTMLMediaElement.prototype.play = function () { return Promise.resolve(); };
window.HTMLMediaElement.prototype.pause = function () {};
window.HTMLMediaElement.prototype.load = function () {};

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const code = fs.readFileSync(path.join(REPO, "web/assets/app.js"), "utf8");
window.eval(code);
await sleep(1200);

const $ = (s) => window.document.querySelector(s);
const $$ = (s) => [...window.document.querySelectorAll(s)];

const report = [];
const check = (name, cond, extra = "") => report.push(`${cond ? "PASS" : "FAIL"}  ${name}${extra ? " — " + extra : ""}`);

check("home hero rendered", !!$("#hero-play"), $("#view h1")?.textContent || "");
check("8 rows on home", $$(".row").length >= 8, `${$$(".row").length} rows`);
check("cards rendered", $$(".card").length > 40, `${$$(".card").length} cards`);
check("cards have covers", ($(".card img")?.getAttribute("src") || "").startsWith("/api/cover/"), $(".card img")?.getAttribute("src"));
check("latency pill updated", $("#latency-value").textContent !== "–", $("#latency-value").textContent + " ms");

// Click a card play button → queue + player
const fab = $("[data-play]");
fab.dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(700);
check("player shows a track", $("#now-title").textContent !== "Nothing playing", $("#now-title").textContent);
check("player art set", ($("#now-art").style.backgroundImage || "").includes("/api/cover/"));
check("audio src assigned", !!$("#audio").src, $("#audio").src.split("/").slice(-1)[0]);

// Navigate to search
[...window.document.querySelectorAll(".nav-item")].find((b) => b.dataset.view === "search")
  .dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(600);
check("genre tiles on search", $$(".tile").length >= 12, `${$$(".tile").length} tiles`);

// Search flow
const input = $("#search-input");
input.value = "midnight";
input.dispatchEvent(new window.Event("input", { bubbles: true }));
await sleep(700);
check("search returns songs", $$(".track").length > 0, `${$$(".track").length} song rows`);
check("search top result", !!$(".card"), $(".card .ct")?.textContent || "");

// Library without auth
[...window.document.querySelectorAll(".nav-item")].find((b) => b.dataset.view === "library")
  .dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(600);
check("library prompts sign-in", !!$("#signin-cta"), $("#view h1")?.textContent || "");

// Sign up through the modal
$("#signin-cta").dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(200);
$("#auth-switch-btn").dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(100);
const form = $("#auth-form");
form.querySelector("[name=name]").value = "UI Tester";
form.querySelector("[name=email]").value = `ui${Date.now()}@test.dev`;
form.querySelector("[name=password]").value = "secret1";
form.dispatchEvent(new window.Event("submit", { bubbles: true, cancelable: true }));
await sleep(1200);
check("signup stored token", !!window.localStorage.getItem("banu.token"), [$("#auth-error")?.textContent, $("#auth-title")?.textContent].join(" | "));
check("avatar updated", $("#avatar").textContent === "U", $("#avatar").textContent);

// Like a track from search results (track lists carry the like buttons)
[...window.document.querySelectorAll(".nav-item")].find((b) => b.dataset.view === "search")
  .dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(500);
const si = $("#search-input");
si.value = "neon";
si.dispatchEvent(new window.Event("input", { bubbles: true }));
await sleep(800);
const likeBtn = $("[data-like]");
const likeId = likeBtn.dataset.like;
likeBtn.dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(700);
const mirrored = $$("[data-like]").filter((b) => b.dataset.like === likeId && b.classList.contains("liked"));
check("like button toggles", likeBtn.classList.contains("liked") || mirrored.length > 0, `${$$(".liked").length} liked / ${likeId}`);

// Queue drawer
$("#btn-queue").dispatchEvent(new window.Event("click", { bubbles: true }));
await sleep(300);
check("queue drawer opens", $("#drawer").classList.contains("open"), `${$$("#drawer-body .track").length} queued`);

console.log(report.join("\n"));
console.log("\nerrors:", errors.length ? errors.slice(0, 8) : "none");
process.exit(report.some((r) => r.startsWith("FAIL")) || errors.length ? 1 : 0);
