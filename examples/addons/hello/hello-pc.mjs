// Optional PC program for the Hello add-on. Dockmo never starts it: you run
// it yourself (node hello-pc.mjs) with the token shown when you turned the
// add-on on:  DOCKMO_TOKEN=dkm_... DOCKMO_API=http://127.0.0.1:<port>/ext/v1 node hello-pc.mjs
const api = process.env.DOCKMO_API;
const token = process.env.DOCKMO_TOKEN;
if (!api || !token) {
  console.error("Set DOCKMO_API and DOCKMO_TOKEN (see Automation > Add-ons in Dockmo settings).");
  process.exit(1);
}
const headers = { Authorization: `Bearer ${token}`, "Content-Type": "application/json" };

async function push(values) {
  const r = await fetch(`${api}/values`, { method: "POST", headers, body: JSON.stringify({ values }) });
  if (!r.ok) console.error("push failed", r.status, await r.text());
}

await push({ message: `Hello from ${process.platform}` });

// Wait for button presses from the widget (long poll).
let after = 0;
for (;;) {
  try {
    const r = await fetch(`${api}/events?after=${after}`, { headers });
    if (!r.ok) throw new Error(`HTTP ${r.status}`);
    const { events, next } = await r.json();
    after = next;
    for (const e of events) {
      console.log(`${e.device} pressed ${e.event}`);
      await push({ message: `Hi, ${e.device || "phone"}! (${new Date().toLocaleTimeString()})` });
    }
  } catch (err) {
    console.error(String(err));
    await new Promise((r) => setTimeout(r, 5000));
  }
}
