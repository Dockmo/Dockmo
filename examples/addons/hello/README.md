# Hello, an example Dockmo add-on

Shows a message pushed by its PC program, the CPU use, and a button that
sends a "press" event back. See [docs/ADDONS.md](../../../docs/ADDONS.md).

1. Copy this folder into Dockmo's add-ons folder (Settings → Automation →
   Add-ons shows where), press **Look again** and turn **Hello** on. Copy
   the token it shows.
2. In the layout editor, add an **Add-on widget** and pick **Hello · Hello**.
3. Optional: run the PC program (Node.js 18+):

   ```sh
   DOCKMO_API=http://127.0.0.1:<port>/ext/v1 DOCKMO_TOKEN=dkm_... node hello-pc.mjs
   ```

   Press **Say hi** on the phone; the first press asks for approval on the PC.
