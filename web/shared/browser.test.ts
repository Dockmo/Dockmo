import { test } from "node:test";
import assert from "node:assert/strict";
import { detectBrowser, defaultDeviceName } from "./browser.ts";

const UA = {
  iphone: "Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1",
  ipad13: "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Safari/605.1.15",
  android: "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Mobile Safari/537.36",
  samsung: "Mozilla/5.0 (Linux; Android 14; SM-A546B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/25.0 Chrome/121.0.0.0 Mobile Safari/537.36",
  firefox: "Mozilla/5.0 (Android 14; Mobile; rv:125.0) Gecko/125.0 Firefox/125.0",
};

test("detects browsers", () => {
  assert.equal(detectBrowser(UA.iphone, 5), "ios-safari");
  assert.equal(detectBrowser(UA.ipad13, 5), "ios-safari");
  assert.equal(detectBrowser(UA.ipad13, 0), "desktop");
  assert.equal(detectBrowser(UA.android, 5), "android-chrome");
  assert.equal(detectBrowser(UA.samsung, 5), "samsung");
  assert.equal(detectBrowser(UA.firefox, 5), "firefox");
});

test("default names", () => {
  assert.equal(defaultDeviceName(UA.iphone, 5), "iPhone");
  assert.equal(defaultDeviceName(UA.ipad13, 5), "iPad");
  assert.equal(defaultDeviceName(UA.android, 5), "Android phone");
});
