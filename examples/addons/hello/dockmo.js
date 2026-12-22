// Dockmo add-on helper (MIT OR Apache-2.0). Copy this file into your add-on
// folder and load it with <script src="dockmo.js"></script>.
//
//   Dockmo.onUpdate((values, topics, theme) => { ... })  new data arrived
//   Dockmo.send("press", { any: "json" })               button event to your PC program
//   Dockmo.onResult((event, ok, error) => { ... })       what happened to it
//   Dockmo.setEmpty(true)                                ask to be hidden ("hide when empty")
(function () {
  "use strict";
  var state = { values: {}, topics: {}, theme: { dark: true, accent: "", look: "" } };
  var updates = [];
  var results = [];
  function post(msg) {
    msg.dockmo = 1;
    window.parent.postMessage(msg, "*");
  }
  window.addEventListener("message", function (ev) {
    if (ev.source !== window.parent) return;
    var m = ev.data;
    if (!m || m.dockmo !== 1) return;
    if (m.type === "init" || m.type === "data") {
      if (m.values) state.values = m.values;
      if (m.topics) state.topics = m.topics;
      if (m.theme) state.theme = m.theme;
      document.documentElement.dataset.theme = state.theme.dark ? "dark" : "light";
      updates.forEach(function (f) { f(state.values, state.topics, state.theme); });
    } else if (m.type === "result" || m.type === "waiting") {
      results.forEach(function (f) { f(m.event, m.type === "result" ? m.ok : null, m.error || (m.type === "waiting" ? "waiting" : null)); });
    }
  });
  window.Dockmo = {
    onUpdate: function (f) { updates.push(f); f(state.values, state.topics, state.theme); },
    onResult: function (f) { results.push(f); },
    send: function (event, data) { post({ type: "event", event: event, data: data === undefined ? null : data }); },
    setEmpty: function (empty) { post({ type: "empty", empty: !!empty }); },
    get values() { return state.values; },
    get topics() { return state.topics; },
    get theme() { return state.theme; },
  };
  post({ type: "ready" });
})();
