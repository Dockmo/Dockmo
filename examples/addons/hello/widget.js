// Everything shown is set with textContent, never innerHTML.
var msg = document.getElementById("msg");
var cpu = document.getElementById("cpu");
var status = document.getElementById("status");

Dockmo.onUpdate(function (values, topics) {
  if (typeof values.message === "string") msg.textContent = values.message;
  var c = topics.cpu;
  cpu.textContent = c && typeof c.usage === "number" ? "CPU " + Math.round(c.usage) + "%" : "";
});

document.getElementById("press").addEventListener("click", function () {
  Dockmo.send("press", { at: Date.now() });
});

Dockmo.onResult(function (event, ok, error) {
  status.textContent = error === "waiting" ? "Approve on the PC…" : ok ? "Sent" : "Not sent: " + error;
});
