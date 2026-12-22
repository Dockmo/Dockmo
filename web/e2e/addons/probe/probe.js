// Tries everything an add-on must not be able to do; e2e reads the result.
var res = [];
function check(name, f) {
  try { var v = f(); res.push(name + (v === "blocked" ? "=blocked" : "=OPEN")); }
  catch (e) { res.push(name + "=blocked"); }
}
check("cookie", function () { return document.cookie, "open"; });
check("storage", function () { return localStorage.length, "open"; });
check("parent", function () { return parent.document.title, "open"; });
check("inline", function () { return window.__inline ? "open" : "blocked"; });
var s = document.createElement("script"); s.textContent = "window.__inline = 1"; document.head.appendChild(s);
check("inline2", function () { return window.__inline ? "open" : "blocked"; });
var img = new Image(); img.src = "https://example.com/x.png";
fetch("/api/info").then(function () { res.push("fetch=OPEN"); done(); }, function () { res.push("fetch=blocked"); done(); });
function done() { document.getElementById("out").textContent = "probe: " + res.join(" "); }
Dockmo.onUpdate(function (values, topics) {
  document.getElementById("val").textContent = "msg=" + (values.message || "") + " cpu=" + (topics.cpu ? "yes" : "no");
  Dockmo.setEmpty(values.message === "hide");
});
